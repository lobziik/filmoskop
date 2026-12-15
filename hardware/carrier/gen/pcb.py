"""Builds carrier.kicad_pcb with KiCad's pcbnew module. Runs under KiCad's bundled Python.

Why: footprints placed by the API keep KiCad's own geometry, and every pad position that the
mechanics depend on is checked after placement (EVM headers, ETH header). Nets come from the
netlist that `kicad-cli` exported from the schematic, so the board cannot drift from it.

How: called by generate.py as `<kicad python> -I pcb.py <project dir> <netlist> <2|4>`.
"""

from __future__ import annotations

import math
import sys
from pathlib import Path
from typing import Dict, List, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

import pcbnew  # noqa: E402  (KiCad module, only in KiCad's Python)

import design  # noqa: E402
import rules  # noqa: E402
import footprints  # noqa: E402
from footprints import eth_pin_xy  # noqa: E402
from keepout import screw_circles  # noqa: E402
from schematic import stable_uuid  # noqa: E402
from sexpr import parse  # noqa: E402

KICAD_FP = Path("/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints")
ORIGIN = (50.0, 150.0)  # page position of the cape origin (lower left corner)
TOL_NM = 1000  # 1 µm
MECHANICAL_PADS = {"", "MP"}
# Parts whose silkscreen reference collides with a neighbour: reference goes to the Fab layer.
DENSE_REFS = {"C3", "C4", "C5", "C8"}


class BoardError(RuntimeError):
    """The board cannot be built as the design requires."""


def to_page(x: float, y: float) -> Tuple[float, float]:
    """Cape coordinates (mm, Y up) -> page coordinates (mm, Y down)."""
    return ORIGIN[0] + x, ORIGIN[1] - y


def vec(x: float, y: float) -> pcbnew.VECTOR2I:
    """Page mm -> KiCad vector in nm."""
    return pcbnew.VECTOR2I(pcbnew.FromMM(x), pcbnew.FromMM(y))


def read_pin_nets(net_file: Path) -> Dict[str, Dict[str, str]]:
    """Ref -> pin -> net name, from the exported netlist."""
    out: Dict[str, Dict[str, str]] = {}
    for net in parse(net_file.read_text(encoding="utf-8")).child("nets").children("net"):
        name = str(net.child("name")[1])
        for node in net.children("node"):
            out.setdefault(str(node.child("ref")[1]), {})[str(node.child("pin")[1])] = name
    return out


def load_footprint(fpid: str, project: Path) -> pcbnew.FOOTPRINT:
    """Loads `Lib:Name` from the KiCad library or the project library."""
    lib, name = fpid.split(":")
    path = project.parent / "lib" / "carrier.pretty" if lib == "carrier" else KICAD_FP / f"{lib}.pretty"
    fp = pcbnew.FootprintLoad(str(path), name)
    if fp is None:
        raise BoardError(f"footprint {fpid} not found in {path}")
    fp.SetFPID(pcbnew.LIB_ID(lib, name))
    return fp


def pad_at(fp: pcbnew.FOOTPRINT, number: str) -> Tuple[float, float]:
    """Page position (mm) of pad `number`."""
    pads = [p for p in fp.Pads() if p.GetNumber() == number]
    if len(pads) != 1:
        raise BoardError(f"{fp.GetReference()}: {len(pads)} pads named {number!r}")
    pos = pads[0].GetPosition()
    return pcbnew.ToMM(pos.x), pcbnew.ToMM(pos.y)


def near(a: Tuple[float, float], b: Tuple[float, float]) -> bool:
    """True if two page positions match within TOL_NM."""
    return all(abs(pcbnew.FromMM(p) - pcbnew.FromMM(q)) <= TOL_NM for p, q in zip(a, b))


def field_of(fp: pcbnew.FOOTPRINT, name: str) -> pcbnew.PCB_FIELD:
    """Returns the footprint field `name`. Raises if the footprint has no such field."""
    found = [f for f in fp.GetFields() if f.GetName() == name]
    if len(found) != 1:
        raise BoardError(f"{fp.GetReference()}: {len(found)} fields named {name!r}")
    return found[0]


def place_header(fp: pcbnew.FOOTPRINT, pin1: Tuple[float, float]) -> None:
    """Places a BBB 2x23 socket and checks pins 1, 2, 3, 46 against SRM fig. 70."""
    p1 = to_page(*pin1)
    want = {"1": p1, "2": (p1[0], p1[1] - 2.54), "3": (p1[0] + 2.54, p1[1]),
            "46": (p1[0] + 22 * 2.54, p1[1] - 2.54)}
    fp.SetPosition(vec(*p1))
    for n, xy in want.items():
        if not near(pad_at(fp, n), xy):
            raise BoardError(f"{fp.GetReference()} pin {n} at {pad_at(fp, n)}, expected {xy}")


ETH_ROTATIONS = (0, 180)


def anchored(board: pcbnew.BOARD, place: design.Place, eth_rot: int) -> Tuple[float, float, float]:
    """Page position and rotation of a part. A part with an ETH anchor turns with the ETH.

    Without an anchor: the cape position. With one: the anchor pad position plus the offset,
    both turned by `eth_rot` (the ETH must be on the board already).
    """
    if place.anchor is None:
        x, y = to_page(place.x, place.y)
        return x, y, place.rot
    ref, pad_number = place.anchor
    if ref != "J3":
        raise BoardError(f"anchor {place.anchor}: only ETH (J3) pads can anchor a part")
    fp = board.FindFootprintByReference(ref)
    pad = None if fp is None else fp.FindPadByNumber(pad_number)
    if pad is None:
        raise BoardError(f"anchor {place.anchor} not on the board: place J3 first")
    sign = 1 if eth_rot == 0 else -1
    ax, ay = pcbnew.ToMM(pad.GetPosition().x), pcbnew.ToMM(pad.GetPosition().y)
    # Cape offset (Y up) to page offset (Y down), turned with the ETH.
    return ax + sign * place.x, ay - sign * place.y, (place.rot + eth_rot) % 360


def place_eth(fp: pcbnew.FOOTPRINT, centre: Tuple[float, float], rot: int) -> None:
    """Puts the ETH socket on the bottom side: the ETH hangs upside down.

    `rot` 0: USB-C end at +X, pin 1 row on the P2 side. 180: USB-C end at -X, pin 1 row on
    the P1 side. Other angles do not fit: the ETH is 78 mm long, the board 54.6 mm high.
    """
    if rot not in ETH_ROTATIONS:
        raise BoardError(f"ETH rotation {rot} is not in {ETH_ROTATIONS}")
    c = to_page(*centre)
    fp.SetPosition(vec(*c))
    fp.Flip(vec(*c), pcbnew.FLIP_DIRECTION_TOP_BOTTOM)
    ref_at = fp.Reference().GetPosition()
    fp.Rotate(vec(*c), pcbnew.EDA_ANGLE(float(rot), pcbnew.DEGREES_T))
    # Keep the reference on the band A side for both rotations: band B is full.
    fp.Reference().SetPosition(ref_at)
    fp.Reference().SetTextAngleDegrees(0)
    sign = 1 if rot == 0 else -1
    for pin in (1, 20, 21, 40):
        lx, ly = eth_pin_xy(pin)
        want = (c[0] + sign * lx, c[1] - sign * ly)
        if not near(pad_at(fp, str(pin)), want):
            raise BoardError(f"ETH pin {pin} at {pad_at(fp, str(pin))}, expected {want}")


# Only these libraries may sit on the bottom side inside the ETH outline: chip passives,
# well below the ~11 mm gap (1x20 socket ~8.5 mm + ETH header plastic ~2.5 mm, docs/04 §2.3).
LOW_UNDER_ETH = ("Resistor_SMD", "Capacitor_SMD")


def under_eth(board: pcbnew.BOARD) -> List[str]:
    """Bottom footprints inside the ETH outline that are not low chip passives."""
    cx, cy = to_page(*design.ETH_CENTRE)
    x0, x1 = cx - footprints.ETH_W / 2, cx + footprints.ETH_W / 2
    y0, y1 = cy - footprints.ETH_H / 2, cy + footprints.ETH_H / 2
    found: List[str] = []
    for fp in board.GetFootprints():
        if not fp.IsFlipped() or fp.GetReference() == "J3":
            continue
        bb = fp.GetBoundingBox(False)
        inside = (pcbnew.ToMM(bb.GetRight()) > x0 and pcbnew.ToMM(bb.GetLeft()) < x1
                  and pcbnew.ToMM(bb.GetBottom()) > y0 and pcbnew.ToMM(bb.GetTop()) < y1)
        lib = str(fp.GetFPID().GetLibNickname())
        if inside and lib not in LOW_UNDER_ETH:
            found.append(f"{fp.GetReference()} ({lib}) is under the ETH; only {LOW_UNDER_ETH} fit")
    return found


# JLC silkscreen floor (jlcpcb.com/capabilities/pcb-capabilities): text 1.0 mm high,
# lines 0.15 mm. KiCad library footprints draw silk with 0.12 mm.
SILK_TEXT = 1.0
SILK_W = 0.15
SILK_LAYERS = (pcbnew.F_SilkS, pcbnew.B_SilkS)


def silk_to_jlc(fp: pcbnew.FOOTPRINT) -> None:
    """Brings the silkscreen of a footprint up to the JLC floor. Call before the flip.

    Widens silk lines to SILK_W and sets silk text to SILK_TEXT / SILK_W. Pad-to-silk
    clearance (0.15 mm) is a DRC rule; fix a failure in the footprint or the placement.
    """
    for text in [fp.Reference(), fp.Value()] + [t for t in fp.GraphicalItems()
                                                if isinstance(t, pcbnew.PCB_TEXT)]:
        if text.GetLayer() in SILK_LAYERS:
            text.SetTextSize(pcbnew.VECTOR2I(pcbnew.FromMM(SILK_TEXT), pcbnew.FromMM(SILK_TEXT)))
            text.SetTextThickness(pcbnew.FromMM(SILK_W))
    for item in fp.GraphicalItems():
        if (isinstance(item, pcbnew.PCB_SHAPE) and item.GetLayer() in SILK_LAYERS
                and pcbnew.ToMM(item.GetWidth()) < SILK_W):
            item.SetWidth(pcbnew.FromMM(SILK_W))


def outline(board: pcbnew.BOARD) -> None:
    """Board edge: the BBB cape rectangle plus design.CASE_MARGIN on every side."""
    x0, y0, x1, y1 = design.BOARD
    pts = [to_page(x0, y0), to_page(x1, y0), to_page(x1, y1), to_page(x0, y1)]
    for a, b in zip(pts, pts[1:] + pts[:1]):
        seg = pcbnew.PCB_SHAPE(board)
        seg.SetShape(pcbnew.SHAPE_T_SEGMENT)
        seg.SetStart(vec(*a))
        seg.SetEnd(vec(*b))
        seg.SetLayer(pcbnew.Edge_Cuts)
        seg.SetWidth(pcbnew.FromMM(0.1))
        board.Add(seg)


EDGE_KEEPOUT = 0.35  # mm: Freerouting ignores KiCad's copper-to-edge rule (0.3 mm, rules.py)


def edge_keepout(board: pcbnew.BOARD, layers: int) -> None:
    """Track and via keepout strips along the four board edges, on all copper layers.

    Freerouting reads rule areas from the DSN, so it keeps routes off the edge.
    """
    x0, y0, x1, y1 = design.BOARD
    k = EDGE_KEEPOUT
    strips = ((x0, y0, x1, y0 + k), (x0, y1 - k, x1, y1), (x0, y0, x0 + k, y1), (x1 - k, y0, x1, y1))
    lset = pcbnew.LSET()
    for layer in (pcbnew.F_Cu, pcbnew.B_Cu, pcbnew.In1_Cu, pcbnew.In2_Cu)[:layers]:
        lset.AddLayer(layer)
    for x0, y0, x1, y1 in strips:
        zone = pcbnew.ZONE(board)
        zone.SetIsRuleArea(True)
        zone.SetLayerSet(lset)
        zone.SetDoNotAllowTracks(True)
        zone.SetDoNotAllowVias(True)
        zone.SetDoNotAllowPads(False)
        zone.SetDoNotAllowFootprints(False)
        zone.SetDoNotAllowZoneFills(False)
        poly = zone.Outline()
        poly.NewOutline()
        for x, y in ((x0, y0), (x1, y0), (x1, y1), (x0, y1)):
            px, py = to_page(x, y)
            poly.Append(pcbnew.FromMM(px), pcbnew.FromMM(py))
        board.Add(zone)


def screw_keepouts(board: pcbnew.BOARD, layers: int) -> int:
    """Track and via keepout circles around screw holes (keepout.py). Returns the count."""
    lset = pcbnew.LSET()
    for layer in (pcbnew.F_Cu, pcbnew.B_Cu, pcbnew.In1_Cu, pcbnew.In2_Cu)[:layers]:
        lset.AddLayer(layer)
    circles = screw_circles(board)
    for cx, cy, r in circles:
        zone = pcbnew.ZONE(board)
        zone.SetIsRuleArea(True)
        zone.SetLayerSet(lset)
        zone.SetDoNotAllowTracks(True)
        zone.SetDoNotAllowVias(True)
        zone.SetDoNotAllowPads(False)
        zone.SetDoNotAllowFootprints(False)
        zone.SetDoNotAllowZoneFills(False)
        poly = zone.Outline()
        poly.NewOutline()
        for k in range(32):
            a = 2 * math.pi * k / 32
            poly.Append(pcbnew.FromMM(cx + r * math.cos(a)), pcbnew.FromMM(cy + r * math.sin(a)))
        board.Add(zone)
    return len(circles)


def gnd_zone(board: pcbnew.BOARD, net: pcbnew.NETINFO_ITEM, layer: int) -> None:
    """A GND plane over the whole board on `layer`."""
    zone = pcbnew.ZONE(board)
    zone.SetLayer(layer)
    zone.SetNet(net)
    zone.SetPadConnection(pcbnew.ZONE_CONNECTION_FULL)
    zone.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
    # KiCad's zone default is 0.5 mm: in a 2.54 mm pin field that leaves 0.04 mm between the
    # cut-outs, so the plane vanished between socket pins (2026-12-14). Use the rule value.
    zone.SetLocalClearance(pcbnew.FromMM(rules.CLEARANCE))
    poly = zone.Outline()
    poly.NewOutline()
    x0, y0, x1, y1 = design.BOARD
    for x, y in (to_page(x0, y0), to_page(x1, y0), to_page(x1, y1), to_page(x0, y1)):
        poly.Append(pcbnew.FromMM(x), pcbnew.FromMM(y))
    board.Add(zone)


def build(project: Path, net_file: Path, layers: int, eth_rot: int) -> None:
    """Builds and saves the board."""
    pin_nets = read_pin_nets(net_file)
    board = pcbnew.CreateEmptyBoard()
    board.SetCopperLayerCount(layers)
    nets: Dict[str, pcbnew.NETINFO_ITEM] = {}
    for name in sorted({n for pins in pin_nets.values() for n in pins.values()}):
        item = pcbnew.NETINFO_ITEM(board, name)
        board.Add(item)
        nets[name] = item
    problems: List[str] = []
    for part in design.parts():
        fp = load_footprint(part.footprint, project)
        fp.SetReference(part.ref)
        fp.SetValue(part.value)
        fp.SetPath(pcbnew.KIID_PATH(f"/{stable_uuid('sym', part.ref)}"))
        for field_name, text in (("Datasheet", part.datasheet), ("Description", part.note)):
            field_of(fp, field_name).SetText(text)
        if part.ref.startswith("H"):
            fp.Reference().SetVisible(False)
        if not part.silk_ref or part.ref in DENSE_REFS:
            # Set before the flip: flipping a bottom part moves F.Fab to B.Fab.
            fp.Reference().SetLayer(pcbnew.F_Fab)
        silk_to_jlc(fp)
        fp.SetDNP(part.dnp)  # same flag as the symbol: schematic parity
        board.Add(fp)
        if part.ref in ("J1", "J2"):
            place_header(fp, (part.place.x, part.place.y))
            if part.ref == "J1":
                # The P1 even row is 0.1 inch from the board edge: put the reference on the
                # inner side, under the odd row.
                x, y = to_page(part.place.x + 11 * 2.54, part.place.y - 2.54)
                fp.Reference().SetPosition(vec(x, y))
        elif part.ref == "J3":
            place_eth(fp, (part.place.x, part.place.y), eth_rot)
        else:
            x, y, rot = anchored(board, part.place, eth_rot)
            fp.SetPosition(vec(x, y))
            fp.SetOrientationDegrees(rot)
            if part.place.bottom:
                fp.Flip(fp.GetPosition(), pcbnew.FLIP_DIRECTION_TOP_BOTTOM)
        wanted = pin_nets.get(part.ref, {})
        pad_numbers = {p.GetNumber() for p in fp.Pads()}
        for pin in set(part.pins) - pad_numbers:
            problems.append(f"{part.ref}: symbol pin {pin} has no pad in {part.footprint}")
        for pad in fp.Pads():
            num = pad.GetNumber()
            if num in wanted:
                pad.SetNet(nets[wanted[num]])
            elif num not in part.pins and num not in MECHANICAL_PADS:
                problems.append(f"{part.ref}: pad {num!r} of {part.footprint} is not in the symbol")
    problems += under_eth(board)
    if problems:
        raise BoardError("\n".join(problems))
    outline(board)
    edge_keepout(board, layers)
    screw_keepouts(board, layers)
    # Drill/place origin at the lower left board corner: CPL and drill coordinates start there.
    board.GetDesignSettings().SetAuxOrigin(vec(*to_page(design.BOARD[0], design.BOARD[1])))
    if layers == 4:
        # SIG / GND / GND / SIG: each outer signal layer has a GND plane one 0.2 mm prepreg
        # away (JLC 4-layer stackup: prepreg ~0.2 mm, core ~1.07 mm between In1 and In2).
        for plane in (pcbnew.In1_Cu, pcbnew.In2_Cu):
            gnd_zone(board, nets[f"/{design.GND}"], plane)
    board.BuildConnectivity()
    pcbnew.ZONE_FILLER(board).Fill(board.Zones())
    out = project / "carrier.kicad_pcb"
    if not pcbnew.SaveBoard(str(out), board):
        raise BoardError(f"cannot save {out}")


if __name__ == "__main__":
    if len(sys.argv) != 5 or sys.argv[3] not in ("2", "4") or sys.argv[4] not in ("0", "180"):
        print("usage: pcb.py <project dir> <netlist> <2|4> <0|180>", file=sys.stderr)
        sys.exit(2)
    try:
        build(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]))
    except BoardError as err:
        print(f"error: {err}", file=sys.stderr)
        sys.exit(1)
