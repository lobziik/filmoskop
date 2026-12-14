"""Routes carrier.kicad_pcb with Freerouting. Runs under KiCad's bundled Python.

Why: the board is connector-to-connector wiring; an autorouter with fixed rules gives a
repeatable result that DRC can check, and a human can refine it later in KiCad.

How: called by generate.py as `<kicad python> -I route.py <project dir> <freerouting jar> <2|4>`.
Steps:
1. 4 layers only: every SMD GND pad gets a short stub and a via into the In1 GND plane.
2. Export Specctra DSN; with 4 layers mark In1.Cu as a power plane (no traces there).
3. Run Freerouting in batch mode (no GUI, no API server, no analytics); import each attempt
   and accept it only if KiCad sees no unconnected item.
4. Add GND pours on F.Cu and B.Cu, fill all zones, save.
"""

from __future__ import annotations

import math
import subprocess
import sys
from pathlib import Path
from typing import List, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

import pcbnew  # noqa: E402  (KiCad module, only in KiCad's Python)

import design  # noqa: E402

GND = f"/{design.GND}"
VIA_D = 0.6
VIA_DRILL = 0.3
STUB_W = 0.4
CLEAR = 0.25  # extra margin over the 0.2 mm clearance (rules.py) for stitching vias
EDGE = 0.6
FREEROUTING_FLAGS = ["--gui.enabled=false", "--api_server.enabled=false",
                     "--usage_and_diagnostic_data.disable_analytics=true",
                     "--user_profile.allow_telemetry=false"]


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
         gnd: int, edge: Tuple[float, float, float, float]) -> bool:
    """True if a via of radius `r` at (x, y) keeps clear of other-net copper and the board edge."""
    if not (edge[0] + EDGE + r <= x <= edge[2] - EDGE - r and edge[1] + EDGE + r <= y <= edge[3] - EDGE - r):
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


def stitch_gnd(board: pcbnew.BOARD) -> int:
    """Adds a via next to every SMD GND pad. Returns the number of vias. Raises if a pad has no room."""
    net = board.FindNet(GND)
    if net is None:
        raise RouteError(f"net {GND} not on the board")
    boxes = obstacles(board)
    ebb = board.GetBoardEdgesBoundingBox()
    edge = (mm(ebb.GetLeft()), mm(ebb.GetTop()), mm(ebb.GetRight()), mm(ebb.GetBottom()))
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
                    if not free(vx, vy, VIA_D / 2, boxes, net.GetNetCode(), edge):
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


def gnd_pour(board: pcbnew.BOARD, layer: int) -> None:
    """A GND pour over the whole board on an outer layer."""
    net = board.FindNet(GND)
    ebb = board.GetBoardEdgesBoundingBox()
    zone = pcbnew.ZONE(board)
    zone.SetLayer(layer)
    zone.SetNet(net)
    zone.SetPadConnection(pcbnew.ZONE_CONNECTION_THERMAL)
    zone.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
    zone.SetAssignedPriority(1)
    poly = zone.Outline()
    poly.NewOutline()
    for x, y in ((ebb.GetLeft(), ebb.GetTop()), (ebb.GetRight(), ebb.GetTop()),
                 (ebb.GetRight(), ebb.GetBottom()), (ebb.GetLeft(), ebb.GetBottom())):
        poly.Append(x, y)
    board.Add(zone)


def export_dsn(board: pcbnew.BOARD, dsn: Path, plane: bool) -> None:
    """Writes the DSN. With a 4-layer board, turns In1.Cu into a power plane layer."""
    if not pcbnew.ExportSpecctraDSN(board, str(dsn)):
        raise RouteError("Specctra DSN export failed")
    if not plane:
        return
    text = dsn.read_text(encoding="utf-8")
    old = "(layer In1.Cu\n      (type signal)"
    if text.count(old) != 1:
        raise RouteError("In1.Cu layer block not found in the DSN; the export format changed")
    dsn.write_text(text.replace(old, "(layer In1.Cu\n      (type power)"), encoding="utf-8")


THREAD_ATTEMPTS = (4, 8, 1)  # the thread count changes the routing order
# Freerouting via cost (its default is 50). Higher = fewer layer changes. On 4 layers the
# maintainer asked for fewer jumps; on 2 layers vias are the only way to cross, keep default.
VIA_COSTS = {2: 50, 4: 200}


def _incomplete(log: Path) -> int:
    """Unrouted connection count from a Freerouting log. Raises if the summary is missing."""
    text = log.read_text(encoding="utf-8")
    marker = '"incomplete_count": '
    if marker not in text:
        raise RouteError(f"no routing summary in {log}")
    return int(text.rsplit(marker, 1)[1].split()[0].rstrip(","))


def _clear_routes(board: pcbnew.BOARD) -> None:
    """Deletes every unlocked track and via (an earlier routing attempt)."""
    for item in [t for t in board.GetTracks() if not t.IsLocked()]:
        board.Delete(item)


def _unconnected(board: pcbnew.BOARD) -> int:
    """Unrouted connections as KiCad counts them (pours are not filled yet)."""
    board.BuildConnectivity()
    return int(board.GetConnectivity().GetUnconnectedCount(True))


ROUNDS = 3  # Freerouting passes per attempt; each pass starts from the routes already in KiCad


def _run_freerouting(jar: Path, dsn: Path, ses: Path, threads: int, layers: int, tag: str) -> int:
    """One Freerouting run. Returns its own unrouted count. Raises if it fails to run."""
    log = dsn.with_name(f"freerouting-{tag}.log")
    ses.unlink(missing_ok=True)
    cmd = ["java", "-jar", str(jar), "-de", str(dsn), "-do", str(ses), "-mp", "100",
           "-mt", str(threads), f"--router.via_costs={VIA_COSTS[layers]}", *FREEROUTING_FLAGS]
    with log.open("w", encoding="utf-8") as out:
        res = subprocess.run(cmd, stdout=out, stderr=subprocess.STDOUT, check=False)
    if res.returncode != 0 or not ses.exists():
        raise RouteError(f"Freerouting failed ({res.returncode}), see {log}")
    return _incomplete(log)


def freeroute(board: pcbnew.BOARD, jar: Path, dsn: Path, ses: Path, layers: int,
              plane: bool) -> str:
    """Routes until KiCad's own connectivity shows no gap. Returns a short description.

    Freerouting's own "complete" is not enough: its session can import with gaps (seen
    2026-12-09 on the 2-layer board). So each round is imported and checked; a later round
    starts from the routes already on the board and fills the gaps. An attempt that still has
    gaps after ROUNDS is removed before the next thread count. Raises if no attempt is complete.
    """
    results: List[str] = []
    for threads in THREAD_ATTEMPTS:
        for rnd in range(1, ROUNDS + 1):
            export_dsn(board, dsn, plane)
            left = _run_freerouting(jar, dsn, ses, threads, layers, f"mt{threads}-r{rnd}")
            if not pcbnew.ImportSpecctraSES(board, str(ses)):
                raise RouteError(f"Specctra SES import failed ({ses})")
            remove_dangling(board)
            gaps = _unconnected(board)
            if gaps == 0:
                return f"{threads} threads, round {rnd}"
            results.append(f"{threads} threads round {rnd}: Freerouting {left} unrouted, "
                           f"KiCad {gaps} unconnected")
        _clear_routes(board)
    raise RouteError("no complete routing in any attempt:\n" + "\n".join(results))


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


def route(project: Path, jar: Path, layers: int) -> None:
    """Routes the board in place."""
    pcb = project / "carrier.kicad_pcb"
    build = project / "build"
    board = pcbnew.LoadBoard(str(pcb))
    plane = layers == 4
    vias = stitch_gnd(board) if plane else 0
    dsn, ses = build / "carrier.dsn", build / "carrier.ses"
    how = freeroute(board, jar, dsn, ses, layers, plane)
    gnd_pour(board, pcbnew.F_Cu)
    gnd_pour(board, pcbnew.B_Cu)
    board.BuildConnectivity()
    pcbnew.ZONE_FILLER(board).Fill(board.Zones())
    if not pcbnew.SaveBoard(str(pcb), board):
        raise RouteError(f"cannot save {pcb}")
    routed_vias = sum(1 for t in board.GetTracks() if t.Type() == pcbnew.PCB_VIA_T) - vias
    print(f"routed ({how}): {routed_vias} signal vias, {vias} GND stitching vias")


if __name__ == "__main__":
    if len(sys.argv) != 4 or sys.argv[3] not in ("2", "4"):
        print("usage: route.py <project dir> <freerouting jar> <2|4>", file=sys.stderr)
        sys.exit(2)
    try:
        route(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]))
    except RouteError as err:
        print(f"error: {err}", file=sys.stderr)
        sys.exit(1)
