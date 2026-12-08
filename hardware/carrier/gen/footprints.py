"""Writes the ESP32-P4-ETH socket footprint.

Coordinates: datasheets/ESP32-P4-ETH-mechanical.pdf and the size drawing, as listed in
docs/04-carrier.md §2.2. The footprint is drawn as the ETH top view (RJ45 left, USB-C right,
pin 1 row up) with the origin at the board centre. The board file puts it on the bottom side,
so KiCad mirrors it into the view from above.
"""

from __future__ import annotations

from pathlib import Path
from typing import List, Tuple

from sexpr import L, SList, Str, dump

ETH_W = 78.0
ETH_H = 21.0
PITCH = 2.54
ROW_Y = 17.78 / 2  # pin rows 1.61 and 19.39 from the edges: ±8.89 from the centre
PIN1_X = 73.33 - ETH_W / 2  # pins 1 and 40, 4.67 from the USB-C edge
PIN21_X = 25.07 - ETH_W / 2  # pins 20 and 21: hole 22.26 + 2.81
HOLES_X = (22.3 - ETH_W / 2, 76.5 - ETH_W / 2)  # 22.3 and 22.3 + 54.2
HOLES_Y = 18.2 / 2
HOLE_D = 2.2  # TODO(hw): ETH hole diameter is not on the drawing; M2 clearance assumed


def eth_pin_xy(pin: int) -> Tuple[float, float]:
    """Pad position of ETH header pin 1..40 in footprint coordinates (Y down)."""
    if 1 <= pin <= 20:
        return (PIN1_X - PITCH * (pin - 1), -ROW_Y)
    if 21 <= pin <= 40:
        return (PIN21_X + PITCH * (pin - 21), ROW_Y)
    raise ValueError(f"ETH pin {pin} is outside 1..40")


def _line_rect(x1: float, y1: float, x2: float, y2: float, layer: str, w: float) -> SList:
    """An unfilled rectangle on `layer`."""
    return L("fp_rect", L("start", x1, y1), L("end", x2, y2),
             L("stroke", L("width", w), L("type", "solid")), L("fill", False), L("layer", Str(layer)))


def _text(kind: str, value: str, x: float, y: float, layer: str, hide: bool = False) -> SList:
    """A footprint property text."""
    eff = L("effects", L("font", L("size", 1, 1), L("thickness", 0.15)))
    p = L("property", Str(kind), Str(value), L("at", x, y, 0), L("layer", Str(layer)))
    if hide:
        p.append(L("hide", True))
    p.append(eff)
    return p


def eth_socket() -> SList:
    """Two 1x20 sockets and four mounting holes for the ESP32-P4-ETH."""
    items: List[SList] = [
        L("version", 20241229), L("generator", Str("filmoskop_gen")),
        L("generator_version", Str("1")), L("layer", Str("F.Cu")),
        L("descr", Str("Waveshare ESP32-P4-ETH on two 1x20 2.54 mm sockets, 4 M2 holes. "
                       "Courtyard = the sockets. The ETH outline is on F.Fab; pcb.py allows "
                       "only low passives under it (about 11 mm gap).")),
        _text("Reference", "REF**", 0, -ETH_H / 2 - 1.5, "F.SilkS"),
        _text("Value", "ESP32-P4-ETH_Socket", 0, 0, "F.Fab"),
        _text("Footprint", "", 0, 0, "F.Fab", True),
        _text("Datasheet", "docs/datasheets/ESP32-P4-ETH-mechanical.pdf", 0, 0, "F.Fab", True),
        _text("Description", "", 0, 0, "F.Fab", True),
        L("attr", "through_hole"),
        _line_rect(-ETH_W / 2, -ETH_H / 2, ETH_W / 2, ETH_H / 2, "F.Fab", 0.1),
    ]
    for y in (-ROW_Y, ROW_Y):
        items.append(_line_rect(PIN21_X - PITCH / 2 - 0.5, y - PITCH / 2 - 0.5,
                                PIN1_X + PITCH / 2 + 0.5, y + PITCH / 2 + 0.5, "F.CrtYd", 0.05))
    end = PITCH / 2
    for y in (-ROW_Y, ROW_Y):
        x_lo = min(PIN1_X, PIN21_X) - end
        x_hi = max(PIN1_X, PIN21_X) + end
        items.append(_line_rect(x_lo, y - end, x_hi, y + end, "F.SilkS", 0.12))
    usb = L("fp_text", "user", Str("USB-C / microSD"), L("at", ETH_W / 2 - 8, 0, 0),
            L("layer", Str("F.Fab")), L("effects", L("font", L("size", 1, 1), L("thickness", 0.15))))
    items.append(usb)
    for pin in range(1, 41):
        x, y = eth_pin_xy(pin)
        shape = "rect" if pin == 1 else "circle"
        items.append(L("pad", Str(str(pin)), "thru_hole", shape, L("at", x, y), L("size", 1.7, 1.7),
                       L("drill", 1.0), L("layers", Str("*.Cu"), Str("*.Mask"))))
    for hx in HOLES_X:
        for hy in (-HOLES_Y, HOLES_Y):
            items.append(L("pad", Str(""), "np_thru_hole", "circle", L("at", hx, hy),
                           L("size", HOLE_D, HOLE_D), L("drill", HOLE_D),
                           L("layers", Str("*.Cu"), Str("*.Mask"))))
    return L("footprint", Str("ESP32-P4-ETH_Socket"), *items)


def bbb_pin_xy(pin: int) -> Tuple[float, float]:
    """Pad of BBB header pin 1..46 in footprint coordinates (Y down).

    BeagleBone Black SRM fig. 70 (top view): odd pins in one row, pin numbers grow along +X,
    the even row sits 0.1" above the odd row. KiCad's PinSocket_2xNN footprints use the other
    hand (they mate face to face), so they do not fit the BBB grid.
    """
    if not 1 <= pin <= 46:
        raise ValueError(f"BBB header pin {pin} is outside 1..46")
    col = (pin - 1) // 2
    return (PITCH * col, -PITCH if pin % 2 == 0 else 0.0)


def bbb_socket() -> SList:
    """A 2x23 2.54 mm socket with BeagleBone P8/P9 pin numbering, origin at pin 1."""
    x_hi = PITCH * 22
    items: List[SList] = [
        L("version", 20241229), L("generator", Str("filmoskop_gen")),
        L("generator_version", Str("1")), L("layer", Str("F.Cu")),
        L("descr", Str("2x23 2.54 mm socket, BeagleBone Black P8/P9 numbering (SRM fig. 70). "
                       "Even row is 0.1 inch above the odd row, pins grow along +X.")),
        _text("Reference", "REF**", x_hi / 2, -PITCH - 2.5, "F.SilkS"),
        _text("Value", "BBB_Socket_2x23", x_hi / 2, -PITCH / 2, "F.Fab"),
        _text("Footprint", "", 0, 0, "F.Fab", True),
        _text("Datasheet", "docs/datasheets/beaglebone-black-srm.pdf", 0, 0, "F.Fab", True),
        _text("Description", "", 0, 0, "F.Fab", True),
        L("attr", "through_hole"),
        _line_rect(-PITCH / 2, -PITCH * 1.5, x_hi + PITCH / 2, PITCH / 2, "F.Fab", 0.1),
        _line_rect(-PITCH / 2 - 0.12, -PITCH * 1.5 - 0.12, x_hi + PITCH / 2 + 0.12,
                   PITCH / 2 + 0.12, "F.SilkS", 0.12),
        _line_rect(-PITCH / 2 - 0.5, -PITCH * 1.5 - 0.5, x_hi + PITCH / 2 + 0.5, PITCH / 2 + 0.5,
                   "F.CrtYd", 0.05),
    ]
    for pin in range(1, 47):
        x, y = bbb_pin_xy(pin)
        shape = "rect" if pin == 1 else "circle"
        items.append(L("pad", Str(str(pin)), "thru_hole", shape, L("at", x, y), L("size", 1.7, 1.7),
                       L("drill", 1.0), L("layers", Str("*.Cu"), Str("*.Mask"))))
    return L("footprint", Str("BBB_Socket_2x23"), *items)


def evm_standoff() -> SList:
    """M2.5 hole for the EVM standoffs. TI ships 4.5 mm hex standoffs (datasheets/tidrs03.pdf,
    items 6-8): the courtyard is the hex corner circle, not a screw head."""
    r = 4.5 / 2 / 0.866  # across flats 4.5 mm -> corner radius
    items: List[SList] = [
        L("version", 20241229), L("generator", Str("filmoskop_gen")),
        L("generator_version", Str("1")), L("layer", Str("F.Cu")),
        L("descr", Str("M2.5 NPTH for a 4.5 mm hex standoff (EVM, BBB hole pattern)")),
        _text("Reference", "REF**", 0, -3.5, "F.SilkS", True),
        _text("Value", "EVM_Standoff_M2.5", 0, 3.5, "F.Fab"),
        _text("Footprint", "", 0, 0, "F.Fab", True),
        _text("Datasheet", "", 0, 0, "F.Fab", True),
        _text("Description", "", 0, 0, "F.Fab", True),
        L("attr", "exclude_from_pos_files", "exclude_from_bom"),
        L("fp_circle", L("center", 0, 0), L("end", r, 0),
          L("stroke", L("width", 0.05), L("type", "solid")), L("fill", False),
          L("layer", Str("F.CrtYd"))),
        L("fp_circle", L("center", 0, 0), L("end", 2.25, 0),
          L("stroke", L("width", 0.1), L("type", "solid")), L("fill", False),
          L("layer", Str("F.Fab"))),
        L("pad", Str(""), "np_thru_hole", "circle", L("at", 0, 0), L("size", 2.7, 2.7),
          L("drill", 2.7), L("layers", Str("*.Cu"), Str("*.Mask"))),
    ]
    return L("footprint", Str("EVM_Standoff_M2.5"), *items)


def write(pretty_dir: Path) -> None:
    """Writes all project footprints into `pretty_dir`."""
    pretty_dir.mkdir(parents=True, exist_ok=True)
    (pretty_dir / "EVM_Standoff_M2.5.kicad_mod").write_text(dump(evm_standoff()) + "\n",
                                                            encoding="utf-8")
    (pretty_dir / "BBB_Socket_2x23.kicad_mod").write_text(dump(bbb_socket()) + "\n",
                                                          encoding="utf-8")
    (pretty_dir / "ESP32-P4-ETH_Socket.kicad_mod").write_text(dump(eth_socket()) + "\n",
                                                              encoding="utf-8")
