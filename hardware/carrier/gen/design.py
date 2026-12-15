"""Carrier rev A: parts, nets and positions. The single source for the schematic and the board.

Every hardware fact here comes from docs/04-carrier.md, which cites its own sources:
docs/02-eth-proto-pinmap.md (pins), BeagleBone Black SRM fig. 70 (EVM header positions),
datasheets/ESP32-P4-ETH-mechanical.pdf (ETH). `check.py` compares this file against
docs/02-eth-proto-pinmap.md, so a pin change must go to that document first.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Dict, List, Optional, Tuple

GND = "GND"
V5 = "+5V"
V3 = "+3V3"


@dataclass(frozen=True)
class Video:
    """One video line from ESP to EVM P1 (docs/02-eth-proto-pinmap.md, "Видео → EVM P1")."""

    signal: str
    gpio: int
    eth_pin: int
    p1_pin: int
    p1_name: str


# docs/02-eth-proto-pinmap.md, video table. B2 and R2 are not here: rev A ties them to GND
# and gives GPIO2/GPIO20 to PROJ_ON_EXT and GPIO_INIT_DONE (docs/04-carrier.md §4.1).
VIDEO: Tuple[Video, ...] = (
    Video("B3", 3, 14, 34, "Data11"),
    Video("B4", 4, 12, 35, "Data12"),
    Video("B5", 5, 11, 33, "Data13"),
    Video("B6", 6, 10, 31, "Data14"),
    Video("B7", 14, 9, 32, "Data15"),
    Video("G2", 15, 7, 42, "Data5"),
    Video("G3", 16, 6, 39, "Data6"),
    Video("G4", 17, 5, 40, "Data7"),
    Video("G5", 18, 4, 37, "Data8"),
    Video("G6", 19, 2, 38, "Data9"),
    Video("G7", 54, 1, 36, "Data10"),
    Video("R3", 21, 34, 45, "Data0"),
    Video("R4", 22, 32, 46, "Data1"),
    Video("R5", 23, 31, 43, "Data2"),
    Video("R6", 26, 29, 44, "Data3"),
    Video("R7", 27, 27, 41, "Data4"),
    Video("PCLK", 32, 26, 28, "PCLK"),
    Video("HSYNC", 33, 25, 29, "HSYNC"),
    Video("VSYNC", 46, 24, 27, "VSYNC"),
)

# EVM P1 inputs tied to GND: low bits (docs/02, "На GND на стороне EVM") and B2/R2 (rev A).
P1_TIED_LOW: Dict[int, str] = {
    11: "Data18",
    12: "Data19",
    13: "Data22",
    14: "Data21",
    17: "Data20",
    19: "Data23",
    15: "Data16",
    16: "Data17",
}

# ESP32-P4-ETH header names (docs/02-eth-proto-pinmap.md, "Монтаж на макетке").
ETH_NAMES: Dict[int, str] = {
    1: "GPIO54", 2: "GPIO19", 3: "GND", 4: "GPIO18", 5: "GPIO17", 6: "GPIO16", 7: "GPIO15",
    8: "GND", 9: "GPIO14", 10: "GPIO6", 11: "GPIO5", 12: "GPIO4", 13: "GND", 14: "GPIO3",
    15: "GPIO2", 16: "GPIO8", 17: "GPIO7", 18: "GND", 19: "GPIO24", 20: "GPIO25",
    21: "GPIO48", 22: "GPIO47", 23: "GND", 24: "GPIO46", 25: "GPIO33", 26: "GPIO32",
    27: "GPIO27", 28: "GND", 29: "GPIO26", 30: "ESP_EN", 31: "GPIO23", 32: "GPIO22",
    33: "GND", 34: "GPIO21", 35: "GPIO20", 36: "3V3", 37: "3V3_EN", 38: "GND", 39: "VSYS",
    40: "VBUS",
}


def eth_nets() -> Dict[str, Optional[str]]:
    """ETH header pin -> net. None means not connected (docs/04-carrier.md §4.1)."""
    nets: Dict[str, Optional[str]] = {}
    for pin, name in ETH_NAMES.items():
        nets[str(pin)] = GND if name == "GND" else None
    for v in VIDEO:
        nets[str(v.eth_pin)] = v.signal  # straight to EVM P1; PCLK is the exception below
    # PCLK goes through R5 (33 ohm source termination next to the ETH pin, 2026-12-14).
    nets["26"] = "PCLK_SRC"
    nets.update({
        "15": "PROJ_ON_EXT",
        "16": "SCL",
        "17": "SDA",
        "19": "USB_DN",
        "20": "USB_DP",
        "21": "CARD_SW",
        "22": "IR_OUT",
        "35": "INIT_DONE",
        "36": V3,
        "39": "VSYS",
    })
    return nets


def p1_names() -> Dict[int, str]:
    """EVM P1 pin names that the documents give. Other pins stay without a name."""
    names: Dict[int, str] = {1: "GND", 2: "GND", 26: "GPIO_INIT_DONE", 30: "DATAEN"}
    names.update(P1_TIED_LOW)
    for v in VIDEO:
        names[v.p1_pin] = v.p1_name
    return names


def p1_nets() -> Dict[str, Optional[str]]:
    """EVM P1 pin -> net."""
    nets: Dict[str, Optional[str]] = {str(p): None for p in range(1, 47)}
    for p in (1, 2, *P1_TIED_LOW):
        nets[str(p)] = GND
    for v in VIDEO:
        nets[str(v.p1_pin)] = v.signal
    nets["26"] = "INIT_DONE"
    # DLPC DATEN_CMD has no resistor on the EVM (TIDRS01 sheet 3/6); auto framing makes DATEN
    # inside the DLPC (DLPU013 §2.4.1.12.5). R6 (not fitted) can pull the input low later.
    nets["30"] = "DATAEN"
    return nets


P2_NAMES: Dict[int, str] = {
    1: "GND", 2: "GND", 3: "VINTF", 15: "PROJ_ON_EXT", 19: "EXT_SCL", 20: "EXT_SDA",
    43: "HOST_PRESENTZ", 44: "GND", 45: "GND", 46: "GND",
}


def p2_nets() -> Dict[str, Optional[str]]:
    """EVM P2 pin -> net (docs/02-eth-proto-pinmap.md, "EVM P2"; HOST_PRESENTZ to GND)."""
    nets: Dict[str, Optional[str]] = {str(p): None for p in range(1, 47)}
    for p in (1, 2, 43, 44, 45, 46):
        nets[str(p)] = GND
    nets.update({"3": V3, "15": "PROJ_ON_EXT", "19": "SCL", "20": "SDA"})
    return nets


@dataclass(frozen=True)
class Place:
    """Board position in BeagleBone cape coordinates (mm, origin lower left, Y up)."""

    x: float
    y: float
    rot: float = 0.0
    bottom: bool = False
    # (ref, pad): x/y are an offset from that pad for ETH rotation 0. pcb.py turns the offset
    # and `rot` with the ETH, so the part stays next to the same ETH pin in every variant.
    anchor: Optional[Tuple[str, str]] = None


@dataclass(frozen=True)
class Part:
    """One schematic symbol and its footprint."""

    ref: str
    lib_id: str
    value: str
    footprint: str
    pins: Dict[str, Optional[str]]
    sch: Tuple[float, float]
    place: Place
    note: str = ""
    dnp: bool = False
    datasheet: str = ""
    in_bom: bool = True
    silk_ref: bool = True  # False: reference goes to the Fab layer (dense rows)
    # True: soldered by hand, not by JLC, even if SMD (hardware/carrier/hand-parts.csv).
    # Decision 2026-12-14: JLC places only basic parts and the USB-C.
    hand: bool = False
    extra: Dict[str, str] = field(default_factory=dict)


BBB_SRM = "docs/datasheets/beaglebone-black-srm.pdf"
ETH_MECH = "docs/datasheets/ESP32-P4-ETH-mechanical.pdf"
FP_R0603 = "Resistor_SMD:R_0603_1608Metric"
FP_C0603 = "Capacitor_SMD:C_0603_1608Metric"
FP_C0805 = "Capacitor_SMD:C_0805_2012Metric"
FP_C1206 = "Capacitor_SMD:C_1206_3216Metric"
FP_SOCKET_2X23 = "carrier:BBB_Socket_2x23"
FP_TP = "carrier:TestPoint_D1.5"
FP_HOLE_M25 = "carrier:EVM_Standoff_M2.5"
FP_HOLE_M3 = "MountingHole:MountingHole_3.2mm_M3"

# BeagleBone Black SRM fig. 70, inches -> mm (docs/04-carrier.md §2.1).
INCH = 25.4
P2_PIN1 = (0.800 * INCH, 0.075 * INCH)
P1_PIN1 = (0.800 * INCH, 1.975 * INCH)
EVM_HOLES = ((0.575, 0.125), (0.575, 2.025), (3.175, 0.250), (3.175, 1.900))
CAPE_W = 3.400 * INCH
CAPE_H = 2.150 * INCH
# The carrier is larger than the cape on every side: room for 4 M3 case screws at the corners
# (maintainer request 2026-12-14). All placement stays in cape coordinates; the board edge is
# at -CASE_MARGIN .. CAPE + CASE_MARGIN.
CASE_MARGIN = 4.0
CASE_HOLE_INSET = 3.5  # hole centre to both edges: M3 head 5.5 mm stays 0.75 mm inside the edge
BOARD = (-CASE_MARGIN, -CASE_MARGIN, CAPE_W + CASE_MARGIN, CAPE_H + CASE_MARGIN)  # x0, y0, x1, y1
CASE_HOLES = tuple((x, y) for x in (BOARD[0] + CASE_HOLE_INSET, BOARD[2] - CASE_HOLE_INSET)
                   for y in (BOARD[1] + CASE_HOLE_INSET, BOARD[3] - CASE_HOLE_INSET))
# ETH centre under the board: centred between the P1/P2 inner rows and on the cape length.
ETH_CENTRE = (CAPE_W / 2, (0.175 + 1.975) / 2 * INCH)


def _two(ref: str, lib: str, value: str, fp: str, a: str, b: str, sch: Tuple[float, float],
         place: Place, note: str = "") -> Part:
    """A two-pin part: pin 1 on net `a`, pin 2 on net `b`."""
    return Part(ref, lib, value, fp, {"1": a, "2": b}, sch, place, note)


XH2 = "Connector_JST:JST_XH_B2B-XH-A_1x02_P2.50mm_Vertical"


def parts() -> List[Part]:
    """All parts of the carrier.

    Top side: the EVM sockets and standoffs only. Bottom side: the ETH, all connectors and
    every SMD part, so JLCPCB assembles one side. Band A between P2 and the ETH (y 6..16):
    power. Band B between the ETH and P1 (y 39..48): peripheral connectors. Video lines go
    straight from the ETH pads to P1; only PCLK has a series resistor (R5). Placement is a draft.
    """
    bottom = True
    out: List[Part] = [
        Part("J1", "carrier:EVM_P1", "EVM P1", FP_SOCKET_2X23, p1_nets(), (60, 90),
             Place(*P1_PIN1), "BBB P8 position", datasheet=BBB_SRM),
        Part("J2", "carrier:EVM_P2", "EVM P2", FP_SOCKET_2X23, p2_nets(), (160, 90),
             Place(*P2_PIN1), "BBB P9 position", datasheet=BBB_SRM),
        Part("J3", "carrier:ESP32-P4-ETH", "ESP32-P4-ETH", "carrier:ESP32-P4-ETH_Socket",
             eth_nets(), (270, 90), Place(*ETH_CENTRE, bottom=bottom),
             "ETH hangs under the board", datasheet=ETH_MECH),
        # Band A, bottom: power input and 5 V rail.
        Part("J4", "Connector:USB_C_Receptacle_PowerOnly_6P", "USB-C 5V in",
             "Connector_USB:USB_C_Receptacle_GCT_USB4125-xx-x-0190_6P_TopMnt_Horizontal",
             {"A5": "CC1", "B5": "CC2", "A9": "VBUS_IN", "B9": "VBUS_IN", "A12": GND,
              "B12": GND, "SH": GND}, (50, 200),
             # The receptacle mouth stays at the left board edge (moves with CASE_MARGIN).
             Place(3.5 - CASE_MARGIN, 10.8, 270, bottom)),
        _two("R1", "Device:R", "5.1k", FP_R0603, "CC1", GND, (80, 200),
             Place(10.5, 9, 90, bottom)),
        _two("R2", "Device:R", "5.1k", FP_R0603, "CC2", GND, (95, 200),
             Place(10.5, 14, 90, bottom)),
        _two("J6", "Connector_Generic:Conn_01x02", "Power switch", XH2, "VBUS_IN", "5V_SW",
             (90, 240), Place(24, 12.3, 0, bottom)),
        # JLC has no basic PTC fuse (jlcsearch 2026-12-14): soldered by hand. An 1812 is easy
        # to solder and to change after the EVM peak current is measured.
        Part("F1", "Device:Polyfuse", "PTC 2A 1812", "Fuse:Fuse_1812_4532Metric",
             {"1": "5V_SW", "2": V5}, (130, 200), Place(33.5, 11.5, 0, bottom),
             "TODO(hw): hold current after EVM peak current is measured", hand=True),
        # Basic at JLC (C7420377). 6.5 V stand-off: no leakage at USB 5.25 V; CC pull-downs
        # only (R1, R2), so the source stays at 5 V.
        _two("D1", "Device:D_TVS", "SMBJ6.5CA", "Diode_SMD:D_SMB", V5, GND, (160, 200),
             Place(41, 11.5, 0, bottom)),
        # The EVM has its own 2x 100 uF on the 5 V input (TIDRS01 sheet 2, C32/C43 at J3).
        _two("C1", "Device:C", "22u 25V", FP_C1206, V5, GND, (180, 200),
             Place(48.5, 11.5, 90, bottom)),
        _two("C2", "Device:C", "22u 25V", FP_C1206, V5, GND, (200, 200),
             Place(52.5, 11.5, 90, bottom)),
        _two("C3", "Device:C", "10u", FP_C0805, V5, GND, (215, 200), Place(65, 11.5, 90, bottom)),
        _two("J7", "Connector_Generic:Conn_01x02", "EVM 5V (J3)", XH2, V5, GND, (230, 200),
             Place(69.5, 12.3, 0, bottom), "TODO(hw): J3 connector type on the EVM"),
        Part("D2", "Device:D_Schottky", "SS34", "Diode_SMD:D_SMA", {"1": "VSYS", "2": V5},
             (200, 240), Place(79, 13.5, 0, bottom),
             "Stops ETH USB power from feeding the EVM rail"),
        # PCLK source termination (review 2026-12-14): 33 ohm next to ETH pin 26, under the ETH
        # (chip R only there). ~60 ohm line, ~25-30 ohm GPIO driver.
        _two("R5", "Device:R", "33", FP_R0603, "PCLK_SRC", "PCLK", (240, 240),
             Place(0, -3.3, 90, bottom, anchor=("J3", "26")), "PCLK source termination"),
        # DATEN pull-down pad, not fitted (DNP): fit 10k only if the DLPC needs a defined level.
        Part("R6", "Device:R", "10k", FP_R0603, {"1": "DATAEN", "2": GND}, (255, 240),
             Place(P1_PIN1[0] + 14 * 2.54, 56.0, 90, bottom), "DNP: DATEN pull-down", dnp=True),
        # Band B, bottom: peripheral connectors.
        Part("J8", "Connector_Generic:Conn_01x04", "AS5600 (Qwiic)",
             "Connector_JST:JST_SH_SM04B-SRSS-TB_1x04-1MP_P1.00mm_Horizontal",
             {"1": GND, "2": V3, "3": "SDA", "4": "SCL"}, (290, 200), Place(9, 43, 0, bottom),
             hand=True),
        Part("J9", "Connector_Generic:Conn_01x05", "Card: PN532 + switch",
             "Connector_JST:JST_PH_B5B-PH-K_1x05_P2.00mm_Vertical",
             {"1": GND, "2": V3, "3": "SDA", "4": "SCL", "5": "CARD_SW"}, (330, 200),
             Place(17, 42, 0, bottom)),
        _two("C8", "Device:C", "100n", FP_C0603, "CARD_SW", GND, (380, 240),
             Place(27, 46.5, 0, bottom)),
        Part("J10", "Connector_Generic:Conn_01x03", "IR TSOP4838",
             "Connector_JST:JST_PH_B3B-PH-K_1x03_P2.00mm_Vertical",
             {"1": "IR_OUT", "2": GND, "3": "IR_VS"}, (370, 200), Place(31.5, 42, 0, bottom)),
        _two("R4", "Device:R", "100", FP_R0603, V3, "IR_VS", (330, 240), Place(42.5, 40.5, 0, bottom)),
        _two("C6", "Device:C", "4.7u", FP_C0805, "IR_VS", GND, (345, 240),
             Place(42.5, 43.5, 0, bottom)),
        _two("C7", "Device:C", "100n", FP_C0603, "IR_VS", GND, (360, 240),
             Place(42.5, 46.5, 0, bottom)),
        Part("J11", "Connector_Generic:Conn_01x03", "USB-JTAG (debug)",
             "Connector_PinHeader_2.54mm:PinHeader_1x03_P2.54mm_Vertical",
             {"1": "USB_DN", "2": "USB_DP", "3": GND}, (410, 200), Place(48, 43, 90, bottom)),
        _two("R3", "Device:R", "100k", FP_R0603, "PROJ_ON_EXT", GND, (290, 240),
             Place(56.8, 43.5, 90, bottom), "Projector off until firmware sets PROJ_ON_EXT"),
        # VINTF decoupling next to P2.3, between the P2 tails and band A.
        _two("C4", "Device:C", "10u", FP_C0805, V3, GND, (250, 240),
             Place(P2_PIN1[0] + 2.54, 7.4, 0, bottom), "Near P2.3 VINTF"),
        _two("C5", "Device:C", "100n", FP_C0603, V3, GND, (265, 240),
             Place(P2_PIN1[0] + 6, 7.4, 0, bottom)),
    ]
    # Test points: 5 x 2 at 4.1 mm pitch. The silkscreen shows the value: a net name of at most
    # 4 characters, 1.0 mm high (JLC minimum), about 3.9 mm wide. Rows 39.8 / 43.6: clear of
    # the ETH socket silk below and the H4 standoff hole above. No test point on PCLK or VSYNC:
    # a pad there is a 20 mm stub (review 2026-12-14); probe the P1 socket tails (P1.28, P1.27).
    tps = [("5V_SW", "5VSW"), (V5, "5V"), ("VSYS", "VSYS"), (V3, "3V3"), (GND, "GND"),
           (GND, "GND"), ("SDA", "SDA"), ("SCL", "SCL"), ("PROJ_ON_EXT", "PROJ"),
           ("INIT_DONE", "INIT")]
    for i, (net, label) in enumerate(tps):
        out.append(Part(f"TP{i + 1}", "Connector:TestPoint", label, FP_TP, {"1": net},
                        (40 + 15 * i, 290),
                        Place(59.3 + 4.1 * (i % 5), 39.8 + 3.8 * (i // 5), 0, bottom),
                        in_bom=False))
    for i, (hx, hy) in enumerate(EVM_HOLES):
        out.append(Part(f"H{i + 1}", "Mechanical:MountingHole", "EVM M2.5", FP_HOLE_M25, {},
                        (250 + 15 * i, 290), Place(hx * INCH, hy * INCH), in_bom=False))
    for i, (hx, hy) in enumerate(CASE_HOLES):
        out.append(Part(f"H{i + 5}", "Mechanical:MountingHole", "Case M3", FP_HOLE_M3, {},
                        (310 + 15 * i, 290), Place(hx, hy), in_bom=False))
    return out


def nets_of(all_parts: List[Part]) -> Dict[str, List[Tuple[str, str]]]:
    """Net name -> sorted (ref, pin) list, from the part table."""
    nets: Dict[str, List[Tuple[str, str]]] = {}
    for p in all_parts:
        for pin, net in p.pins.items():
            if net is not None:
                nets.setdefault(net, []).append((p.ref, pin))
    return {k: sorted(v) for k, v in nets.items()}
