"""Routes carrier.kicad_pcb with Freerouting. Runs under KiCad's bundled Python.

Why: the board is connector-to-connector wiring; an autorouter with fixed rules gives a
repeatable result that DRC can check, and a human can refine it later in KiCad.

How: called by generate.py as
`<kicad python> -I route.py <project dir> <java 25+> <freerouting jar> <2|4>`.
Steps:
1. 4 layers only: every SMD GND pad gets a short stub and a via into the In1/In2 GND planes.
2. Export Specctra DSN; with 4 layers mark In1.Cu and In2.Cu as power planes (no traces there).
3. Run Freerouting in batch mode (no GUI, no API server, no analytics); import each attempt
   and accept it only if KiCad sees no unconnected item.
4. 4 layers only: give each signal via a GND via within RETURN_MAX, so the return current
   can change from In1 to In2 next to the signal.
5. Add GND pours on F.Cu and B.Cu, fill all zones, save.
"""

from __future__ import annotations

import math
import re
import subprocess
import sys
from pathlib import Path
from typing import Callable, List, Set, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

import pcbnew  # noqa: E402  (KiCad module, only in KiCad's Python)

import design  # noqa: E402
import rules  # noqa: E402
from keepout import Circle, inside, screw_circles  # noqa: E402

GND = f"/{design.GND}"
VIA_D = 0.6
VIA_DRILL = 0.3
STUB_W = 0.4
CLEAR = 0.25  # extra margin over the 0.2 mm clearance (rules.py) for stitching vias
VIA_HOLE_R = VIA_DRILL / 2
SAME_NET_HOLE_GAP = 0.3  # kicad-druid: hole to hole, same net, min 0.254 mm
NPTH_GAP = 0.6  # from an NPTH hole edge: via copper 0.3 + rules.PROJECT_DRU 0.25, with margin
# mm, signal via to the nearest GND via or GND plated hole. 2 and 3 mm left no room for some
# vias inside the pin fields and the test point grid (2026-12-14). A 2 ns edge covers ~300 mm
# in FR4 (~150 mm/ns); 5 mm is under 2 % of that, so the extra loop has no effect at the
# 15 MHz pixel clock.
RETURN_MAX = 5.0
VIDEO_NETS = {f"/{v.signal}" for v in design.VIDEO} | {"/PCLK_SRC"}
EDGE = 0.6
# Freerouting 2.6.0 setting keys (its freerouting.json). It logs "Unknown settings property"
# for a wrong key and goes on, so a renamed key fails silently: check the log after an update.
FREEROUTING_FLAGS = ["--gui.enabled=false", "--api_server.enabled=false",
                     "--usage_and_diagnostic_data.disable_analytics=true",
                     "--profile.allow_telemetry=false", "--router.autorouter.max_passes=100"]
# Neckdown stays on: without it Freerouting 2.6 routed VBUS_IN at 0.15 mm (2026-12-14). With it,
# a track can get narrower than rules.MIN_WIDTH; `_too_narrow` rejects such an attempt.


class RouteError(RuntimeError):
    """Routing could not finish as required."""


def mm(v: int) -> float:
    """nm -> mm."""
    return float(pcbnew.ToMM(v))


def obstacles(board: pcbnew.BOARD) -> List[Tuple[float, float, float, float, int]]:
    """Copper of other nets as inflated boxes (x0, y0, x1, y1, net code)."""
    boxes: List[Tuple[float, float, float, float, int]] = []
    for fp in board.GetFootprints():
        for pad in fp.Pads():
            bb = pad.GetBoundingBox()
            boxes.append((mm(bb.GetLeft()), mm(bb.GetTop()), mm(bb.GetRight()), mm(bb.GetBottom()),
                          pad.GetNetCode()))
    return boxes


def free(x: float, y: float, r: float, boxes: List[Tuple[float, float, float, float, int]],
         gnd: int, edge: Tuple[float, float, float, float], screws: List[Circle]) -> bool:
    """True if a via of radius `r` at (x, y) keeps clear of other-net copper, the board edge
    and the screw keepouts."""
    if not (edge[0] + EDGE + r <= x <= edge[2] - EDGE - r and edge[1] + EDGE + r <= y <= edge[3] - EDGE - r):
        return False
    if inside(x, y, r, screws):
        return False
    for x0, y0, x1, y1, net in boxes:
        if net == gnd:
            if x0 - 0.1 <= x <= x1 + 0.1 and y0 - 0.1 <= y <= y1 + 0.1:
                return False  # do not drill through a GND pad either
            continue
        dx = max(x0 - x, 0.0, x - x1)
        dy = max(y0 - y, 0.0, y - y1)
        if math.hypot(dx, dy) < r + CLEAR:
            return False
    return True


def plane_check(board: pcbnew.BOARD) -> Callable[[float, float], bool]:
    """Fills the GND planes and returns a test: does a via at (x, y) land in both plane fills?

    A spot can be clear of other copper and still sit in a plane cut-out (an island between
    socket pins); a via there connects to nothing (seen 2026-12-14). The test samples the
    centre and a ring just outside the via. On a board without planes it always passes.
    """
    planes = [z for z in board.Zones() if not z.GetIsRuleArea() and z.GetNetname() == GND
              and (z.IsOnLayer(pcbnew.In1_Cu) or z.IsOnLayer(pcbnew.In2_Cu))]
    if not planes:
        return lambda x, y: True
    board.BuildConnectivity()
    pcbnew.ZONE_FILLER(board).Fill(board.Zones())
    r = VIA_D / 2 + 0.1
    ring = [(0.0, 0.0)] + [(r * math.cos(k * math.pi / 4), r * math.sin(k * math.pi / 4))
                           for k in range(8)]

    def covered(x: float, y: float) -> bool:
        for layer in (pcbnew.In1_Cu, pcbnew.In2_Cu):
            for dx, dy in ring:
                p = pcbnew.VECTOR2I(pcbnew.FromMM(x + dx), pcbnew.FromMM(y + dy))
                if not any(z.IsOnLayer(layer) and z.HitTestFilledArea(layer, p) for z in planes):
                    return False
        return True
    return covered


def stitch_gnd(board: pcbnew.BOARD) -> int:
    """Adds a via next to every SMD GND pad. Returns the number of vias. Raises if a pad has no room."""
    net = board.FindNet(GND)
    if net is None:
        raise RouteError(f"net {GND} not on the board")
    boxes = obstacles(board)
    ebb = board.GetBoardEdgesBoundingBox()
    edge = (mm(ebb.GetLeft()), mm(ebb.GetTop()), mm(ebb.GetRight()), mm(ebb.GetBottom()))
    screws = screw_circles(board)
    on_planes = plane_check(board)
    count = 0
    stuck: List[str] = []
    for fp in board.GetFootprints():
        for pad in fp.Pads():
            if pad.GetNetCode() != net.GetNetCode() or pad.GetAttribute() != pcbnew.PAD_ATTRIB_SMD:
                continue
            pos = pad.GetPosition()
            px, py = mm(pos.x), mm(pos.y)
            bb = pad.GetBoundingBox()
            half = max(mm(bb.GetWidth()), mm(bb.GetHeight())) / 2
            placed = False
            for dist in (half + 0.6, half + 0.9, half + 1.3, half + 1.8):
                for k in range(16):
                    a = 2 * math.pi * k / 16
                    vx, vy = px + dist * math.cos(a), py + dist * math.sin(a)
                    if not free(vx, vy, VIA_D / 2, boxes, net.GetNetCode(), edge, screws):
                        continue
                    if not on_planes(vx, vy):
                        continue
                    via = pcbnew.PCB_VIA(board)
                    via.SetPosition(pcbnew.VECTOR2I(pcbnew.FromMM(vx), pcbnew.FromMM(vy)))
                    via.SetWidth(pcbnew.FromMM(VIA_D))
                    via.SetDrill(pcbnew.FromMM(VIA_DRILL))
                    via.SetNet(net)
                    via.SetLocked(True)
                    board.Add(via)
                    trk = pcbnew.PCB_TRACK(board)
                    trk.SetStart(pos)
                    trk.SetEnd(via.GetPosition())
                    trk.SetWidth(pcbnew.FromMM(STUB_W))
                    trk.SetLayer(pcbnew.B_Cu if pad.IsOnLayer(pcbnew.B_Cu) else pcbnew.F_Cu)
                    trk.SetNet(net)
                    trk.SetLocked(True)
                    board.Add(trk)
                    boxes.append((vx - VIA_D / 2, vy - VIA_D / 2, vx + VIA_D / 2, vy + VIA_D / 2,
                                  net.GetNetCode()))
                    count += 1
                    placed = True
                    break
                if placed:
                    break
            if not placed:
                stuck.append(f"{fp.GetReference()}.{pad.GetNumber()}")
    if stuck:
        raise RouteError(f"no room for a GND via next to: {', '.join(stuck)}")
    return count


Point = Tuple[float, float]


def _seg_dist(p: Point, a: Point, b: Point) -> float:
    """Distance from point p to segment a-b (mm)."""
    ax, ay = a
    dx, dy = b[0] - ax, b[1] - ay
    n2 = dx * dx + dy * dy
    k = 0.0 if n2 == 0 else max(0.0, min(1.0, ((p[0] - ax) * dx + (p[1] - ay) * dy) / n2))
    return math.hypot(p[0] - (ax + k * dx), p[1] - (ay + k * dy))


def _xy(v: pcbnew.VECTOR2I) -> Point:
    """KiCad position -> (x, y) in mm."""
    return mm(v.x), mm(v.y)


class _Copper:
    """Copper and holes that a new through GND via must keep clear of (mm)."""

    def __init__(self, board: pcbnew.BOARD, gnd: int) -> None:
        self.gnd = gnd
        # (start, end, half width, net) for tracks; a via is a zero-length track.
        self.tracks: List[Tuple[Point, Point, float, int]] = []
        # (centre, hole radius, net) for vias and plated holes, for hole-to-hole gaps.
        self.holes: List[Tuple[Point, float, int]] = []
        # (x0, y0, x1, y1, net) for pad copper; (centre, radius) for NPTH holes.
        self.pads: List[Tuple[float, float, float, float, int]] = []
        self.npth: List[Tuple[Point, float]] = []
        for t in board.GetTracks():
            if t.Type() == pcbnew.PCB_VIA_T:
                c = _xy(t.GetPosition())
                self.add_via(c, mm(t.GetWidth(pcbnew.F_Cu)) / 2, mm(t.GetDrillValue()) / 2,
                             t.GetNetCode())
            else:
                self.tracks.append((_xy(t.GetStart()), _xy(t.GetEnd()), mm(t.GetWidth()) / 2,
                                    t.GetNetCode()))
        for fp in board.GetFootprints():
            for pad in fp.Pads():
                c = _xy(pad.GetPosition())
                drill = pad.GetDrillSize()
                hole_r = mm(min(drill.x, drill.y)) / 2
                if pad.GetAttribute() == pcbnew.PAD_ATTRIB_NPTH:
                    self.npth.append((c, mm(max(drill.x, drill.y)) / 2))
                    continue
                bb = pad.GetBoundingBox()
                self.pads.append((mm(bb.GetLeft()), mm(bb.GetTop()), mm(bb.GetRight()),
                                  mm(bb.GetBottom()), pad.GetNetCode()))
                if pad.GetAttribute() == pcbnew.PAD_ATTRIB_PTH:
                    self.holes.append((c, hole_r, pad.GetNetCode()))

    def add_via(self, c: Point, r: float, hole_r: float, net: int) -> None:
        """Registers a via as copper and as a hole."""
        self.tracks.append((c, c, r, net))
        self.holes.append((c, hole_r, net))

    def fits(self, c: Point) -> bool:
        """True if a GND via at c keeps every clearance of rules.py and the JLC rules."""
        r = VIA_D / 2
        for a, b, half, net in self.tracks:
            if net != self.gnd and _seg_dist(c, a, b) < half + r + CLEAR:
                return False
        for x0, y0, x1, y1, net in self.pads:
            d = math.hypot(max(x0 - c[0], 0.0, c[0] - x1), max(y0 - c[1], 0.0, c[1] - y1))
            if net != self.gnd and d < r + CLEAR:
                return False
            if net == self.gnd and d < 0.1:
                return False  # not on top of a GND pad
        for h, hole_r, net in self.holes:
            gap = SAME_NET_HOLE_GAP if net == self.gnd else 0.45  # kicad-druid hole to hole
            if math.hypot(c[0] - h[0], c[1] - h[1]) < VIA_HOLE_R + hole_r + gap:
                return False
        for h, hole_r in self.npth:
            if math.hypot(c[0] - h[0], c[1] - h[1]) < hole_r + NPTH_GAP:
                return False
        return True

    def gnd_return_near(self, c: Point) -> bool:
        """True if a GND via or GND plated hole is within RETURN_MAX of c."""
        return any(net == self.gnd and math.hypot(c[0] - h[0], c[1] - h[1]) <= RETURN_MAX
                   for h, _, net in self.holes)


def plan_return_vias(board: pcbnew.BOARD,
                     video: Set[str]) -> Tuple[List[Point], List[str], List[str]]:
    """Finds a GND via spot within RETURN_MAX of every signal via without a GND return near it.

    With GND on In1 and In2, a signal that changes from F.Cu to B.Cu changes its reference
    plane; the return current crosses through the nearest GND via. Changes nothing on the
    board. Returns (spots, video vias without room, other vias without room).
    """
    net = board.FindNet(GND)
    if net is None:
        raise RouteError(f"net {GND} not on the board")
    copper = _Copper(board, net.GetNetCode())
    screws = screw_circles(board)
    on_planes = plane_check(board)
    ebb = board.GetBoardEdgesBoundingBox()
    x0, y0 = mm(ebb.GetLeft()) + EDGE + VIA_D / 2, mm(ebb.GetTop()) + EDGE + VIA_D / 2
    x1, y1 = mm(ebb.GetRight()) - EDGE - VIA_D / 2, mm(ebb.GetBottom()) - EDGE - VIA_D / 2
    signal_vias = [t for t in board.GetTracks()
                   if t.Type() == pcbnew.PCB_VIA_T and t.GetNetCode() != net.GetNetCode()]
    spots: List[Point] = []
    stuck_video: List[str] = []
    stuck_other: List[str] = []
    for sv in signal_vias:
        c = _xy(sv.GetPosition())
        if copper.gnd_return_near(c):
            continue
        spot = None
        for dist in (0.9, 1.1, 1.4, 1.7, 2.0, 2.5, 3.0, 4.0, RETURN_MAX):
            for k in range(24):
                a = 2 * math.pi * k / 24
                p = (c[0] + dist * math.cos(a), c[1] + dist * math.sin(a))
                if (x0 <= p[0] <= x1 and y0 <= p[1] <= y1 and not inside(p[0], p[1], VIA_D / 2, screws)
                        and copper.fits(p) and on_planes(p[0], p[1])):
                    spot = p
                    break
            if spot is not None:
                break
        name = f"{sv.GetNetname()} via at ({c[0]:.2f}, {c[1]:.2f})"
        if spot is None:
            (stuck_video if sv.GetNetname() in video else stuck_other).append(name)
            continue
        spots.append(spot)
        copper.add_via(spot, VIA_D / 2, VIA_HOLE_R, net.GetNetCode())
    return spots, stuck_video, stuck_other


def add_gnd_vias(board: pcbnew.BOARD, spots: List[Point]) -> None:
    """Adds locked GND vias at `spots` (mm, page coordinates)."""
    net = board.FindNet(GND)
    if net is None:
        raise RouteError(f"net {GND} not on the board")
    for x, y in spots:
        via = pcbnew.PCB_VIA(board)
        via.SetPosition(pcbnew.VECTOR2I(pcbnew.FromMM(x), pcbnew.FromMM(y)))
        via.SetWidth(pcbnew.FromMM(VIA_D))
        via.SetDrill(pcbnew.FromMM(VIA_DRILL))
        via.SetNet(net)
        via.SetLocked(True)
        board.Add(via)


def gnd_pour(board: pcbnew.BOARD, layer: int) -> None:
    """A GND pour over the whole board on an outer layer."""
    net = board.FindNet(GND)
    ebb = board.GetBoardEdgesBoundingBox()
    zone = pcbnew.ZONE(board)
    zone.SetLayer(layer)
    zone.SetNet(net)
    zone.SetPadConnection(pcbnew.ZONE_CONNECTION_THERMAL)
    zone.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
    zone.SetLocalClearance(pcbnew.FromMM(rules.CLEARANCE))  # not KiCad's 0.5 mm default
    zone.SetAssignedPriority(1)
    poly = zone.Outline()
    poly.NewOutline()
    for x, y in ((ebb.GetLeft(), ebb.GetTop()), (ebb.GetRight(), ebb.GetTop()),
                 (ebb.GetRight(), ebb.GetBottom()), (ebb.GetLeft(), ebb.GetBottom())):
        poly.Append(x, y)
    board.Add(zone)


PLANE_LAYERS = ("In1.Cu", "In2.Cu")


def export_dsn(board: pcbnew.BOARD, dsn: Path, plane: bool) -> None:
    """Writes the DSN. With a 4-layer board, turns In1.Cu and In2.Cu into power plane layers."""
    if not pcbnew.ExportSpecctraDSN(board, str(dsn)):
        raise RouteError("Specctra DSN export failed")
    if not plane:
        return
    text = dsn.read_text(encoding="utf-8")
    for layer in PLANE_LAYERS:
        old = f"(layer {layer}\n      (type signal)"
        if text.count(old) != 1:
            raise RouteError(f"{layer} layer block not found in the DSN; the export format changed")
        text = text.replace(old, f"(layer {layer}\n      (type power)")
    dsn.write_text(text, encoding="utf-8")


# Freerouting 2.6.0 routes in one thread; the thread count changes only the optimizer, which
# can still give a different result. Each attempt starts from an empty board.
# (optimizer threads, start ripup cost, via cost). Freerouting 2.6 routes in one thread, so a
# repeat with the same settings gives the same board; ripup and via cost change the result.
# Via cost 50 is Freerouting's default; both variants route signals on F.Cu and B.Cu only
# (4 layers: In1/In2 are GND planes), so vias are the only way to cross. 200 on 4 layers pushed
# tracks into narrow gaps (0.112 mm neckdown, 2026-12-14). Freerouting 2.1.0 never applied the
# via cost, so every board before 2026-12-14 was routed with 50.
ATTEMPTS = ((4, 100, 50), (8, 200, 50), (4, 50, 50), (4, 400, 50),
            (4, 100, 35), (4, 100, 80), (8, 800, 50), (4, 25, 50))


_SUMMARY = re.compile(r"Auto-routing stage completed:.*\((\d+) unrouted and \d+ violations\)")
_UNKNOWN = re.compile(r"Unknown settings property: (\S+)|Failed to apply CLI router setting: (\S+)")


def _incomplete(log: Path) -> int:
    """Unrouted count from a Freerouting 2.6 log.

    Raises if the summary is missing or if Freerouting ignored one of our settings.
    """
    text = log.read_text(encoding="utf-8")
    ignored = [a or b for a, b in _UNKNOWN.findall(text)]
    if ignored:
        raise RouteError(f"Freerouting ignored settings {ignored}: the keys changed, see {log}")
    found = _SUMMARY.findall(text)
    if not found:
        raise RouteError(f"no routing summary in {log}")
    return int(found[-1])


def _clear_routes(board: pcbnew.BOARD) -> None:
    """Deletes every unlocked track and via (an earlier routing attempt)."""
    for item in [t for t in board.GetTracks() if not t.IsLocked()]:
        board.Delete(item)


def _unconnected(board: pcbnew.BOARD) -> int:
    """Unrouted connections as KiCad counts them (pours are not filled yet)."""
    board.BuildConnectivity()
    return int(board.GetConnectivity().GetUnconnectedCount(True))


ROUNDS = 3  # Freerouting passes per attempt; each pass starts from the routes already in KiCad


def _run_freerouting(java: Path, jar: Path, dsn: Path, ses: Path, attempt: Tuple[int, int, int],
                     tag: str) -> int:
    """One Freerouting run. Returns its own unrouted count. Raises if it fails to run."""
    log = dsn.with_name(f"freerouting-{tag}.log")
    ses.unlink(missing_ok=True)
    cmd = [str(java), "-jar", str(jar), "-de", str(dsn), "-do", str(ses),
           f"--router.max_threads={attempt[0]}", f"--router.scoring.start_ripup_costs={attempt[1]}",
           f"--router.scoring.via_costs={attempt[2]}",
           *FREEROUTING_FLAGS]
    with log.open("w", encoding="utf-8") as out:
        res = subprocess.run(cmd, stdout=out, stderr=subprocess.STDOUT, check=False)
    if res.returncode != 0 or not ses.exists():
        raise RouteError(f"Freerouting failed ({res.returncode}), see {log}")
    return _incomplete(log)


def freeroute(board: pcbnew.BOARD, java: Path, jar: Path, dsn: Path, ses: Path, layers: int,
              plane: bool) -> Tuple[str, int, List[str]]:
    """Routes until KiCad's own connectivity shows no gap. Returns a short description.

    Freerouting's own "complete" is not enough: its session can import with gaps (seen
    2026-12-09 on the 2-layer board). So each round is imported and checked; a later round
    starts from the routes already on the board and fills the gaps. An attempt that still has
    gaps after ROUNDS is removed before the next thread count. With GND planes an attempt also
    needs a return via spot next to every video via (plan_return_vias). Returns (description,
    return vias added, non-video vias without a return via). Raises if no attempt is complete.
    """
    results: List[str] = []
    for attempt in ATTEMPTS:
        tag = f"mt{attempt[0]}-rip{attempt[1]}-via{attempt[2]}"
        for rnd in range(1, ROUNDS + 1):
            export_dsn(board, dsn, plane)
            left = _run_freerouting(java, jar, dsn, ses, attempt, f"{tag}-r{rnd}")
            if not pcbnew.ImportSpecctraSES(board, str(ses)):
                raise RouteError(f"Specctra SES import failed ({ses})")
            remove_dangling(board)
            narrow = _too_narrow(board)
            if narrow:
                results.append(f"{tag} round {rnd}: tracks under rules.MIN_WIDTH: {narrow}")
                break  # a later round keeps these tracks: start the next attempt
            gaps = _unconnected(board)
            if gaps:
                results.append(f"{tag} round {rnd}: Freerouting {left} unrouted, "
                               f"KiCad {gaps} unconnected")
                continue
            if not plane:
                return f"{tag}, round {rnd}", 0, []
            spots, stuck_video, stuck_other = plan_return_vias(board, VIDEO_NETS)
            if stuck_video:
                results.append(f"{tag} round {rnd}: no GND return via within {RETURN_MAX} mm "
                               f"of {stuck_video}")
                break  # a later round keeps these vias: start the next attempt
            add_gnd_vias(board, spots)
            return f"{tag}, round {rnd}", len(spots), stuck_other
        _clear_routes(board)
    raise RouteError("no complete routing in any attempt:\n" + "\n".join(results))


def _too_narrow(board: pcbnew.BOARD) -> List[str]:
    """Unlocked tracks narrower than rules.MIN_WIDTH of their net class: 'net width' items."""
    width_of = {n: rules.MIN_WIDTH["Power"] for n in rules.POWER_NETS}
    width_of.update({n: rules.MIN_WIDTH["Supply3V3"] for n in rules.SUPPLY_3V3})
    width_of.update({n: rules.MIN_WIDTH["Ground"] for n in rules.GROUND})
    found = set()
    for t in board.GetTracks():
        if t.Type() == pcbnew.PCB_VIA_T or t.IsLocked():
            continue
        want = width_of.get(t.GetNetname(), rules.MIN_WIDTH["Default"])
        if mm(t.GetWidth()) < want - 1e-6:
            found.add(f"{t.GetNetname()} {mm(t.GetWidth()):.3f}<{want}")
    return sorted(found)


def remove_dangling(board: pcbnew.BOARD) -> int:
    """Deletes autorouter leftovers: tracks with a free end and vias that join fewer than two items.

    Repeats until nothing changes, because one removal can free the next end. Returns the count.
    """
    removed = 0
    while True:
        board.BuildConnectivity()
        conn = board.GetConnectivity()
        doomed = []
        for item in board.GetTracks():
            if item.IsLocked():
                continue
            if item.Type() == pcbnew.PCB_VIA_T:
                if len(conn.GetConnectedItems(item)) < 2:
                    doomed.append(item)
            elif conn.TestTrackEndpointDangling(item, False):
                doomed.append(item)
        if not doomed:
            return removed
        for item in doomed:
            # Delete, not Remove: Remove leaves a dangling SWIG owner and breaks GetTracks().
            board.Delete(item)
        removed += len(doomed)


def route(project: Path, java: Path, jar: Path, layers: int) -> None:
    """Routes the board in place."""
    pcb = project / "carrier.kicad_pcb"
    build = project / "build"
    board = pcbnew.LoadBoard(str(pcb))
    plane = layers == 4
    vias = stitch_gnd(board) if plane else 0
    dsn, ses = build / "carrier.dsn", build / "carrier.ses"
    how, returns, no_room = freeroute(board, java, jar, dsn, ses, layers, plane)
    gnd_pour(board, pcbnew.F_Cu)
    gnd_pour(board, pcbnew.B_Cu)
    board.BuildConnectivity()
    pcbnew.ZONE_FILLER(board).Fill(board.Zones())
    if not pcbnew.SaveBoard(str(pcb), board):
        raise RouteError(f"cannot save {pcb}")
    routed_vias = sum(1 for t in board.GetTracks() if t.Type() == pcbnew.PCB_VIA_T) - vias - returns
    print(f"routed ({how}): {routed_vias} signal vias, {vias} GND stitching vias, "
          f"{returns} GND return vias")
    for name in no_room:
        print(f"no room for a GND return via (not a video net): {name}")


if __name__ == "__main__":
    if len(sys.argv) != 5 or sys.argv[4] not in ("2", "4"):
        print("usage: route.py <project dir> <java> <freerouting jar> <2|4>", file=sys.stderr)
        sys.exit(2)
    try:
        route(Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3]), int(sys.argv[4]))
    except RouteError as err:
        print(f"error: {err}", file=sys.stderr)
        sys.exit(1)
