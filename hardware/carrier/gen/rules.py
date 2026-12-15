"""Design rules and net classes for the carrier, written into carrier.kicad_pro and carrier.kicad_dru.

The same rules serve both variants (2 and 4 copper layers, see generate.py).

JLC rules: `../jlc/drc/` holds the kicad-druid JLCPCB rule files (MIT, see its README).
`dru()` writes the file for the layer count plus `PROJECT_DRU`: JLC recommended values that
are stricter than the minimums (jlcpcb.com/capabilities/pcb-capabilities, read 2026-12-14).
DRC fails on any violation of both sets.

Numbers: signal tracks 0.15 mm, clearance 0.2 mm on every class, copper-to-edge 0.3 mm.
kicad-druid wants 0.2 mm from a track to a THT pad; one clearance for all items keeps
Freerouting inside that rule, because Freerouting does not read custom rules.
Two tracks pass between 2.54 mm THT pads of 1.5 mm (footprints.py):
2 x 0.15 + 3 x 0.2 = 0.9 <= 1.04 mm gap. Track edge to the 1.0 mm hole is then 0.45 mm,
above the JLC recommended 0.35 mm.
Silkscreen: text 1.0 mm high, lines and strokes 0.15 mm (JLC "Minimum text height",
"Minimum Line Width"). dfm.py checks the line width of silkscreen graphics.
One thermal spoke is enough: every GND pad also reaches the In1/In2 planes through its own
via or plated hole.
Format: KiCad 10 net settings, version 5. KiCad 10 drops version 4 classes when the GUI opens
the project (seen 2026-12-09: only "Default" with 0.2 mm stayed), while kicad-cli and pcbnew
read them. `NETCLASS_KEYS` lists the keys that KiCad 10.0.8 itself writes.
Power width: the EVM wants a 5 V 3 A supply (DLPU049, docs/03-dlp2000-startup.md §1); a 1 mm
outer-layer trace gives margin for that, with short lengths on this board.
"""

from __future__ import annotations

from pathlib import Path
from typing import Dict, List, Union

Json = Union[str, int, float, bool, None, List["Json"], Dict[str, "Json"]]

POWER_NETS = ("/+5V", "/VBUS_IN", "/5V_SW", "/VSYS")
GROUND = ("/GND",)
SUPPLY_3V3 = ("/+3V3", "/IR_VS")

CLEARANCE = 0.2  # mm, every net class (kicad-druid "JLCPCB: Pad to Trace")

# Smallest track width per net class (mm), checked by DRC (PROJECT_DRU) and by route.py after
# each Freerouting attempt. KiCad does not check the class width itself, and Freerouting 2.6
# can route a class narrower (seen 2026-12-14: VBUS_IN at 0.15 mm without neckdown, a signal
# at 0.112 mm with neckdown). The minimums allow the short neckdown into a small pad:
# - Power 0.6: Freerouting necks VBUS_IN to 0.6 mm at the USB-C, whose VBUS pads are 0.76 mm
#   wide with 0.45 mm gaps (2026-12-14). F1 holds 2 A; 0.6 mm of 1 oz outer copper carries
#   about 2 A at 10 degC rise (IPC-2221), and the neck is short.
# - Supply3V3, Ground 0.3: under 0.5 A on tracks (GND also has pours and planes).
# - Default 0.15: the signal width.
MIN_WIDTH = {"Default": 0.15, "Power": 0.6, "Supply3V3": 0.3, "Ground": 0.3}
DRC_DIR = Path(__file__).resolve().parents[1] / "jlc" / "drc"
UPSTREAM_DRU = {2: "JLCPCB-2L-1oz.kicad_dru", 4: "JLCPCB-4L-1oz.kicad_dru"}

# Appended after the upstream rules. KiCad applies the last matching rule, so these values
# must be equal to or stricter than the upstream ones.
PROJECT_DRU = """
# --- Filmoskop carrier: JLC recommended values (hardware/carrier/gen/rules.py) ---

# JLC "PTH to Track": 0.35mm is recommended, minimum 0.28mm.
(rule "Filmoskop: PTH to Trace (JLC recommended)"
	(condition "A.Type == 'Pad' && A.Pad_Type == 'Through-hole' && A.isPlated() && B.Type == 'Track'")
	(constraint hole_clearance (min 0.35mm))
)

# Upstream allows 0.1 mm tracks; that overrides the board setup minimum. Keep 0.15 mm.
(rule "Filmoskop: Track Width"
	(condition "A.Type == 'Track'")
	(constraint track_width (min 0.15mm))
)
{class_rules}
# Upstream allows 0.2 mm from an NPTH hole to any copper; that overrides the board setup value.
# Keep the board setup value (min_hole_clearance below), as labtroll/KiCad-DesignRules does.
(rule "Filmoskop: NPTH to Copper"
	(condition "A.Type == 'Pad' && A.Pad_Type == 'NPTH, mechanical' && B.Type != 'Pad'")
	(constraint hole_clearance (min 0.25mm))
)
"""


# Net class keys as KiCad 10.0.8 writes them (project saved by the GUI on 2026-12-09).
NETCLASS_KEYS = {"bus_width", "clearance", "diff_pair_gap", "diff_pair_via_gap", "diff_pair_width",
                 "line_style", "microvia_diameter", "microvia_drill", "name", "pcb_color",
                 "priority", "schematic_color", "track_width", "tuning_profile", "via_diameter",
                 "via_drill", "wire_width"}


def _netclass(name: str, track: float, clearance: float, via_d: float, via_drill: float,
              priority: int) -> Dict[str, Json]:
    """One KiCad net class entry. Raises if the keys drift from the KiCad 10 format."""
    entry: Dict[str, Json] = {
        "bus_width": 12, "clearance": clearance, "diff_pair_gap": 0.25,
        "diff_pair_via_gap": 0.25, "diff_pair_width": 0.2, "line_style": 0,
        "microvia_diameter": 0.3, "microvia_drill": 0.1, "name": name,
        "pcb_color": "rgba(0, 0, 0, 0.000)", "priority": priority,
        "schematic_color": "rgba(0, 0, 0, 0.000)", "track_width": track, "tuning_profile": "",
        "via_diameter": via_d, "via_drill": via_drill, "wire_width": 6,
    }
    if set(entry) != NETCLASS_KEYS:
        raise ValueError(f"net class keys {sorted(set(entry) ^ NETCLASS_KEYS)} differ from KiCad 10")
    return entry


def project() -> Dict[str, Json]:
    """The whole carrier.kicad_pro content."""
    patterns: List[Json] = [{"netclass": "Power", "pattern": n} for n in POWER_NETS]
    patterns += [{"netclass": "Supply3V3", "pattern": n} for n in SUPPLY_3V3]
    patterns += [{"netclass": "Ground", "pattern": n} for n in GROUND]
    return {
        "meta": {"filename": "carrier.kicad_pro", "version": 3},
        "board": {
            "design_settings": {
                "rules": {
                    "max_error": 0.005, "min_clearance": CLEARANCE, "min_connection": 0.0,
                    "min_copper_edge_clearance": 0.3, "min_hole_clearance": 0.25,
                    "min_hole_to_hole": 0.25, "min_microvia_diameter": 0.2,
                    "min_microvia_drill": 0.1, "min_resolved_spokes": 1,
                    "min_silk_clearance": 0.15, "min_text_height": 1.0,
                    "min_text_thickness": 0.15, "min_through_hole_diameter": 0.3,
                    "min_track_width": 0.15, "min_via_annular_width": 0.1,
                    "min_via_diameter": 0.5, "solder_mask_to_copper_clearance": 0.0,
                    "use_height_for_length_calcs": True,
                },
            },
        },
        "net_settings": {
            "classes": [
                _netclass("Default", 0.15, CLEARANCE, 0.6, 0.3, 2147483647),
                _netclass("Power", 1.0, CLEARANCE, 0.8, 0.4, 0),
                _netclass("Supply3V3", 0.5, CLEARANCE, 0.6, 0.3, 1),
                _netclass("Ground", 0.5, CLEARANCE, 0.6, 0.3, 2),
            ],
            "meta": {"version": 5},
            "net_colors": {},
            "netclass_assignments": {},
            "netclass_patterns": patterns,
        },
    }


def dru(layers: int) -> str:
    """The carrier.kicad_dru text for `layers` copper layers: upstream JLC rules + PROJECT_DRU."""
    if layers not in UPSTREAM_DRU:
        raise ValueError(f"no JLC rule file for {layers} layers; have {sorted(UPSTREAM_DRU)}")
    upstream = (DRC_DIR / UPSTREAM_DRU[layers]).read_text(encoding="utf-8")
    if not upstream.startswith("(version 1)"):
        raise ValueError(f"{UPSTREAM_DRU[layers]}: expected '(version 1)' at the start")
    class_rules = "".join(
        f"\n# rules.MIN_WIDTH: smallest track of class {name}.\n"
        f"(rule \"Filmoskop: {name} Track Width\"\n"
        f"\t(condition \"A.Type == 'Track' && A.hasNetclass('{name}')\")\n"
        f"\t(constraint track_width (min {width}mm))\n)\n"
        for name, width in MIN_WIDTH.items() if name != "Default")
    return upstream.rstrip("\n") + "\n" + PROJECT_DRU.replace("{class_rules}", class_rules)
