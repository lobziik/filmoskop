"""Checks hand-parts.csv against design.py: every hand-soldered part has a purchase row.

Why: JLC places only basic SMD parts and the USB-C (jlc.py). Everything else on the carrier
is bought in a shop and soldered by hand. The CSV is the shopping list; this check fails when
a part is added, removed or renamed in design.py and the list is not updated.

How: generate.py calls `check(parts, csv_path)`. The CSV column `refs` holds space-separated
references; one part may have several rows (shops, mating housings, cables).
"""

from __future__ import annotations

import csv
from pathlib import Path
from typing import List, Set

from design import Part
from jlc import is_smt

COLUMNS = ["refs", "qty_per_board", "item", "shop", "shop_code", "mpn", "price_czk", "stock",
           "checked", "url", "note"]


class HandPartsError(RuntimeError):
    """hand-parts.csv does not match design.py."""


def hand_refs(parts: List[Part]) -> Set[str]:
    """Fitted references that JLC does not place: through-hole parts and parts marked `hand`."""
    return {p.ref for p in parts
            if p.in_bom and not p.dnp and (p.hand or not is_smt(p.footprint))}


def check(parts: List[Part], path: Path) -> None:
    """Raises HandPartsError if the CSV columns or references differ from design.py."""
    if not path.exists():
        raise HandPartsError(f"{path} missing: it lists where to buy the hand-soldered parts")
    with path.open(encoding="utf-8", newline="") as f:
        reader = csv.DictReader(f)
        if reader.fieldnames != COLUMNS:
            raise HandPartsError(f"{path}: columns {reader.fieldnames} != {COLUMNS}")
        listed: Set[str] = set()
        for n, row in enumerate(reader, start=2):
            refs = row["refs"].split()
            if not refs:
                raise HandPartsError(f"{path}:{n}: empty refs")
            listed.update(refs)
    want = hand_refs(parts)
    missing, extra = want - listed, listed - want
    if missing or extra:
        raise HandPartsError(f"{path}: no row for {sorted(missing)}; "
                             f"not hand-soldered in design.py: {sorted(extra)}")
