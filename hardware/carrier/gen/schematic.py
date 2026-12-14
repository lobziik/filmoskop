"""Writes the carrier schematic (.kicad_sch) and its symbol library from `design.py`.

Each pin gets a local net label at its connection point, so no wires are drawn. Unused pins get
a no-connect flag. Library symbols come from the KiCad installation and are embedded in the
schematic, as KiCad itself does.
"""

from __future__ import annotations

import uuid
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, List, Tuple

from design import ETH_NAMES, P2_NAMES, Part, p1_names
from sexpr import L, SList, Str, dump, parse

KICAD_SYMBOLS = Path("/Applications/KiCad/KiCad.app/Contents/SharedSupport/symbols")
PROJECT = "carrier"
SCH_VERSION = "20250114"
LIB_VERSION = "20241209"
NAMESPACE = uuid.UUID("6f1c2a0e-5d1b-4c8e-9a51-0c6f6b0a7e11")


def stable_uuid(*key: str) -> str:
    """A UUID that stays the same between runs, so KiCad keeps the schematic-board links."""
    return str(uuid.uuid5(NAMESPACE, "/".join(key)))


@dataclass(frozen=True)
class Pin:
    """A symbol pin: number, connection point in symbol units (Y up) and direction in degrees."""

    number: str
    x: float
    y: float
    angle: float


def _font(hide: bool = False) -> SList:
    """Standard 1.27 mm text effects."""
    eff = L("effects", L("font", L("size", 1.27, 1.27)))
    if hide:
        eff.append(L("hide", True))
    return eff


def _prop(name: str, value: str, x: float, y: float, hide: bool = False) -> SList:
    """A symbol property."""
    return L("property", Str(name), Str(value), L("at", x, y, 0), _font(hide))


def _custom_symbol(name: str, left: List[Tuple[int, str]], right: List[Tuple[int, str]],
                   descr: str) -> SList:
    """A connector symbol: `left` pins top to bottom on the left side, `right` on the right."""
    rows = max(len(left), len(right))
    half_w = 15.24
    top = (rows - 1) * 2.54 / 2
    sym = L("symbol", Str(name), L("pin_names", L("offset", 1.016)),
            L("exclude_from_sim", False), L("in_bom", True), L("on_board", True),
            _prop("Reference", "J", 0, top + 2.54), _prop("Value", name, 0, -top - 2.54),
            _prop("Footprint", "", 0, 0, True), _prop("Datasheet", "", 0, 0, True),
            _prop("Description", descr, 0, 0, True))
    body = L("symbol", Str(f"{name}_0_1"),
             L("rectangle", L("start", -half_w, top + 1.27), L("end", half_w, -top - 1.27),
               L("stroke", L("width", 0.254), L("type", "default")),
               L("fill", L("type", "background"))))
    pins = L("symbol", Str(f"{name}_1_1"))
    for items, x, ang in ((left, -half_w - 2.54, 0), (right, half_w + 2.54, 180)):
        for i, (num, pname) in enumerate(items):
            y = top - i * 2.54
            pins.append(L("pin", "passive", "line", L("at", x, y, ang), L("length", 2.54),
                          L("name", Str(pname or "~"), _font()),
                          L("number", Str(str(num)), _font())))
    sym.extend([body, pins, L("embedded_fonts", False)])
    return sym


def custom_symbols() -> List[SList]:
    """EVM P1, EVM P2 and ESP32-P4-ETH symbols with pin names from the documents."""
    p1 = p1_names()
    evm = []
    for name, names, descr in (
        ("EVM_P1", p1, "DLPDLCR2000EVM P1 (BBB P8), docs/02-eth-proto-pinmap.md"),
        ("EVM_P2", P2_NAMES, "DLPDLCR2000EVM P2 (BBB P9), docs/02-eth-proto-pinmap.md"),
    ):
        left = [(n, names.get(n, "")) for n in range(1, 47, 2)]
        right = [(n, names.get(n, "")) for n in range(2, 47, 2)]
        evm.append(_custom_symbol(name, left, right, descr))
    left = [(n, ETH_NAMES[n]) for n in range(1, 21)]
    right = [(n, ETH_NAMES[n]) for n in range(40, 20, -1)]
    eth = _custom_symbol("ESP32-P4-ETH", left, right,
                         "Waveshare ESP32-P4-ETH 40-pin header, docs/02-eth-proto-pinmap.md")
    return evm + [eth]


def write_symbol_lib(path: Path) -> Dict[str, SList]:
    """Writes the project symbol library. Returns the symbols by name."""
    syms = custom_symbols()
    lib = L("kicad_symbol_lib", L("version", LIB_VERSION), L("generator", Str("filmoskop_gen")),
            L("generator_version", Str("1")), *syms)
    path.write_text(dump(lib) + "\n", encoding="utf-8")
    return {str(s[1]): s for s in syms}


def library_symbol(lib_id: str, custom: Dict[str, SList]) -> SList:
    """Returns a copy of the symbol for `lib_id`, renamed for embedding (`Lib:Name`)."""
    lib, name = lib_id.split(":")
    if lib == PROJECT:
        if name not in custom:
            raise KeyError(f"symbol {name} is not in the project library")
        src = parse(dump(custom[name]))
    else:
        text = (KICAD_SYMBOLS / f"{lib}.kicad_sym").read_text(encoding="utf-8")
        found = [s for s in parse(text).children("symbol") if str(s[1]) == name]
        if len(found) != 1:
            raise KeyError(f"symbol {lib_id}: found {len(found)} in the KiCad library")
        src = found[0]
        if any(True for _ in src.children("extends")):
            raise ValueError(f"symbol {lib_id} uses 'extends'; embed its parent instead")
    src[1] = Str(lib_id)
    return src


def symbol_pins(sym: SList) -> List[Pin]:
    """Pins of unit 1, body style 1 (and the common unit 0)."""
    base = str(sym[1]).split(":")[-1]
    pins: List[Pin] = []
    for sub in sym.children("symbol"):
        unit, style = str(sub[1])[len(base) + 1:].split("_")
        if unit not in ("0", "1") or style not in ("0", "1"):
            continue
        for pin in sub.children("pin"):
            at = pin.child("at")
            pins.append(Pin(str(pin.child("number")[1]), float(at[1]), float(at[2]),
                            float(at[3]) if len(at) > 3 else 0.0))
    numbers = [p.number for p in pins]
    if len(set(numbers)) != len(numbers):
        raise ValueError(f"symbol {sym[1]} has duplicate pin numbers in unit 1")
    return pins


def _label(net: str, x: float, y: float, pin_angle: float, key: str) -> SList:
    """A local label at a pin end. The text points away from the symbol body."""
    ang = (pin_angle + 180) % 360
    just = "left" if ang in (0, 90) else "right"
    eff = L("effects", L("font", L("size", 1.27, 1.27)), L("justify", just, "bottom"))
    return L("label", Str(net), L("at", x, y, ang), eff, L("uuid", Str(stable_uuid("lbl", key))))


GRID = 1.27


def snap(v: float) -> float:
    """Rounds a schematic coordinate to the 1.27 mm connection grid."""
    return round(round(v / GRID) * GRID, 4)


def _placed(part: Part, sym: SList, root: str) -> SList:
    """The placed symbol instance."""
    x, y = snap(part.sch[0]), snap(part.sch[1])
    s = L("symbol", L("lib_id", Str(part.lib_id)), L("at", x, y, 0), L("unit", 1),
          L("exclude_from_sim", False), L("in_bom", part.in_bom), L("on_board", True),
          L("dnp", part.dnp), L("uuid", Str(stable_uuid("sym", part.ref))),
          _prop("Reference", part.ref, x, y - 3.81),
          _prop("Value", part.value, x, y + 3.81),
          _prop("Footprint", part.footprint, x, y, True),
          _prop("Datasheet", part.datasheet, x, y, True),
          _prop("Description", part.note, x, y, True))
    for k, v in part.extra.items():
        s.append(_prop(k, v, x, y, True))
    for pin in symbol_pins(sym):
        s.append(L("pin", Str(pin.number), L("uuid", Str(stable_uuid("pin", part.ref, pin.number)))))
    s.append(L("instances", L("project", Str(PROJECT),
                              L("path", Str(f"/{root}"), L("reference", Str(part.ref)),
                                L("unit", 1)))))
    return s


def build(parts: List[Part], out_dir: Path, lib_dir: Path) -> Path:
    """Writes `out_dir/carrier.kicad_sch` and `lib_dir/carrier.kicad_sym`. Returns the schematic."""
    lib_dir.mkdir(parents=True, exist_ok=True)
    custom = write_symbol_lib(lib_dir / f"{PROJECT}.kicad_sym")
    root = stable_uuid("root")
    lib_syms: Dict[str, SList] = {}
    for p in parts:
        if p.lib_id not in lib_syms:
            lib_syms[p.lib_id] = library_symbol(p.lib_id, custom)
    body: List[SList] = []
    for p in parts:
        sym = lib_syms[p.lib_id]
        body.append(_placed(p, sym, root))
        pins = {pin.number: pin for pin in symbol_pins(sym)}
        missing = set(p.pins) - set(pins)
        if missing:
            raise KeyError(f"{p.ref}: pins {sorted(missing)} are not in symbol {p.lib_id}")
        for num, pin in pins.items():
            if num not in p.pins:
                raise KeyError(f"{p.ref}: pin {num} of {p.lib_id} has no net (use None for NC)")
            x, y = round(snap(p.sch[0]) + pin.x, 4), round(snap(p.sch[1]) - pin.y, 4)
            net = p.pins[num]
            if net is None:
                body.append(L("no_connect", L("at", x, y),
                              L("uuid", Str(stable_uuid("nc", p.ref, num)))))
            else:
                body.append(_label(net, x, y, pin.angle, f"{p.ref}.{num}"))
    sch = L("kicad_sch", L("version", SCH_VERSION), L("generator", Str("filmoskop_gen")),
            L("generator_version", Str("1")), L("uuid", Str(root)), L("paper", Str("A2")),
            L("title_block", L("title", Str("Filmoskop carrier rev A")),
              L("comment", 1, Str("Generated by hardware/carrier/gen. Do not edit by hand."))),
            L("lib_symbols", *lib_syms.values()), *body,
            L("sheet_instances", L("path", Str("/"), L("page", Str("1")))),
            L("embedded_fonts", False))
    path = out_dir / f"{PROJECT}.kicad_sch"
    path.write_text(dump(sch) + "\n", encoding="utf-8")
    return path

