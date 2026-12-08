"""Design rules and net classes for the carrier, written into carrier.kicad_pro.

GND is a plane on In1; its class only sets the short stubs from pads to plane vias.

The numbers are conservative for a JLCPCB 4-layer board, so they need no special options.
Signal clearance 0.15 mm and copper-to-edge 0.3 mm are well above JLCPCB's 4-layer minimums.
One thermal spoke is enough: every GND pad also reaches the In1 plane through its own via or
plated hole.
Format: KiCad 10 net settings, version 5. KiCad 10 drops version 4 classes when the GUI opens
the project (seen 2026-12-09: only "Default" with 0.2 mm stayed), while kicad-cli and pcbnew
read them. `NETCLASS_KEYS` lists the keys that KiCad 10.0.8 itself writes.
Power width: the EVM wants a 5 V 3 A supply (DLPU049, docs/03-dlp2000-startup.md §1); a 1 mm
outer-layer trace gives margin for that, with short lengths on this board.
"""

from __future__ import annotations

from typing import Dict, List, Union

Json = Union[str, int, float, bool, None, List["Json"], Dict[str, "Json"]]

POWER_NETS = ("/+5V", "/VBUS_IN", "/5V_SW", "/VSYS")
GROUND = ("/GND",)
SUPPLY_3V3 = ("/+3V3", "/IR_VS")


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
                    "max_error": 0.005, "min_clearance": 0.15, "min_connection": 0.0,
                    "min_copper_edge_clearance": 0.3, "min_hole_clearance": 0.25,
                    "min_hole_to_hole": 0.25, "min_microvia_diameter": 0.2,
                    "min_microvia_drill": 0.1, "min_resolved_spokes": 1,
                    "min_silk_clearance": 0.0, "min_text_height": 0.8,
                    "min_text_thickness": 0.08, "min_through_hole_diameter": 0.3,
                    "min_track_width": 0.2, "min_via_annular_width": 0.1,
                    "min_via_diameter": 0.5, "solder_mask_to_copper_clearance": 0.0,
                    "use_height_for_length_calcs": True,
                },
            },
        },
        "net_settings": {
            "classes": [
                _netclass("Default", 0.2, 0.15, 0.6, 0.3, 2147483647),
                _netclass("Power", 1.0, 0.2, 0.8, 0.4, 0),
                _netclass("Supply3V3", 0.5, 0.15, 0.6, 0.3, 1),
                _netclass("Ground", 0.5, 0.15, 0.6, 0.3, 2),
            ],
            "meta": {"version": 5},
            "net_colors": {},
            "netclass_assignments": {},
            "netclass_patterns": patterns,
        },
    }
