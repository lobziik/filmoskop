"""Keepout circles around screw holes. Runs under KiCad's bundled Python.

Why: a screw head, nut, washer or metal standoff sits on the copper around each mounting
hole. A via or track there can short to the metal when the solder mask wears. The maintainer
asked for more room between the EVM holes and vias (2026-12-14: a VSYS via sat next to one).

How: pcb.py adds one rule area (no tracks, no vias, all copper layers) per circle, so
Freerouting keeps out. route.py checks its own GND vias against the same circles.
"""

from __future__ import annotations

import math
from typing import Dict, List, Tuple

import pcbnew  # KiCad module, only in KiCad's Python

# Footprint name -> keepout radius from the hole centre (mm).
KEEPOUT_R: Dict[str, float] = {
    # M2.5 metal standoff or nut, 5 mm across flats (corner ~2.9 mm), washer ~6 mm.
    "EVM_Standoff_M2.5": 3.5,
    # M3 case screw: head 5.5 mm, washer 7 mm.
    "MountingHole_3.2mm_M3": 4.0,
    # M2 screw and round 3 mm spacer of the ETH (docs/04-carrier.md §2.3). Pins 20/21 are
    # ~2.8 mm from these holes, so the circle stays small enough to reach those pads.
    "ESP32-P4-ETH_Socket": 2.0,
}

Circle = Tuple[float, float, float]  # x, y, radius (mm, page coordinates)


def screw_circles(board: pcbnew.BOARD) -> List[Circle]:
    """One circle per NPTH screw hole of a footprint in KEEPOUT_R. Raises on an unknown hole."""
    out: List[Circle] = []
    for fp in board.GetFootprints():
        holes = [p for p in fp.Pads() if p.GetAttribute() == pcbnew.PAD_ATTRIB_NPTH]
        if not holes:
            continue
        name = str(fp.GetFPID().GetLibItemName())
        if name not in KEEPOUT_R:
            raise ValueError(f"{fp.GetReference()} ({name}) has a hole without a keepout radius")
        for pad in holes:
            pos = pad.GetPosition()
            out.append((pcbnew.ToMM(pos.x), pcbnew.ToMM(pos.y), KEEPOUT_R[name]))
    return out


def inside(x: float, y: float, r: float, circles: List[Circle]) -> bool:
    """True if a round item of radius r at (x, y) touches any keepout circle."""
    return any(math.hypot(x - cx, y - cy) < cr + r for cx, cy, cr in circles)
