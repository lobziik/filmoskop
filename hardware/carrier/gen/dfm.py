"""JLCPCB DFM checks that KiCad's DRC does not cover. Runs under KiCad's bundled Python.

Why: DRC checks our own rules. This adds the fabricator floor from jlc.DFM: track width,
drill size, the annular ring of plated component holes and the silkscreen line width
(KiCad custom rules check silk text, not silk lines).

How: called by generate.py as `<kicad python> -I dfm.py <board>`. Exit code 1 lists problems.
"""

from __future__ import annotations

import sys
from pathlib import Path
from typing import List

sys.path.insert(0, str(Path(__file__).resolve().parent))

import pcbnew  # noqa: E402  (KiCad module, only in KiCad's Python)

from jlc import DFM  # noqa: E402


def check(board: pcbnew.BOARD) -> List[str]:
    """Returns every DFM problem on the board."""
    problems: List[str] = []
    for item in board.GetTracks():
        if item.Type() == pcbnew.PCB_VIA_T:
            drill = pcbnew.ToMM(item.GetDrillValue())
            if drill < DFM["min_drill_mm"]:
                problems.append(f"via at {item.GetPosition()}: drill {drill:.3f} mm")
        elif pcbnew.ToMM(item.GetWidth()) < DFM["min_track_mm"]:
            problems.append(f"track {item.GetNetname()}: width {pcbnew.ToMM(item.GetWidth()):.3f} mm")
    for fp in board.GetFootprints():
        for pad in fp.Pads():
            if pad.GetAttribute() != pcbnew.PAD_ATTRIB_PTH:
                continue
            size = pad.GetSize(pcbnew.F_Cu)
            drill = pad.GetDrillSize()
            d = pcbnew.ToMM(max(drill.x, drill.y))
            ring = (pcbnew.ToMM(min(size.x, size.y)) - pcbnew.ToMM(min(drill.x, drill.y))) / 2
            name = f"{fp.GetReference()}.{pad.GetNumber()}"
            if d < DFM["min_drill_mm"]:
                problems.append(f"{name}: drill {d:.3f} mm")
            if ring < DFM["min_pth_annular_ring_mm"]:
                problems.append(f"{name}: annular ring {ring:.3f} mm < {DFM['min_pth_annular_ring_mm']}")
    silk = (pcbnew.F_SilkS, pcbnew.B_SilkS)
    shapes = [(fp.GetReference(), g) for fp in board.GetFootprints() for g in fp.GraphicalItems()]
    shapes += [("board", g) for g in board.GetDrawings()]
    for owner, g in shapes:
        if isinstance(g, pcbnew.PCB_SHAPE) and g.GetLayer() in silk:
            w = pcbnew.ToMM(g.GetWidth())
            if w < DFM["min_silk_line_mm"]:
                problems.append(f"{owner}: silk line {w:.3f} mm < {DFM['min_silk_line_mm']}")
    return problems


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print("usage: dfm.py <board>", file=sys.stderr)
        sys.exit(2)
    found = check(pcbnew.LoadBoard(sys.argv[1]))
    if found:
        print("JLC DFM problems:\n" + "\n".join(found), file=sys.stderr)
        sys.exit(1)
    print("JLC DFM OK")
