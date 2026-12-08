"""Checks `design.py` against docs/02-eth-proto-pinmap.md.

The pin tables in that document were checked on the prototype. The carrier must use the same
GPIO, header pin and EVM pin for every video line, and the same header pin names.
"""

from __future__ import annotations

import re
from pathlib import Path
from typing import Dict, List, Tuple

from design import ETH_NAMES, VIDEO


class DocMismatch(RuntimeError):
    """`design.py` and the pin map document disagree."""


VIDEO_ROW = re.compile(r"^\|\s*([A-Z]+\d?)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*(\w+)\s*\|\s*(\d+)\s*\|\s*$")
BREAD_ROW = re.compile(r"^\|\s*(\d+)\s*\|\s*([^|]+?)\s*\|[^|]*\|\s*([^|]+?)\s*\|[^|]*\|\s*$")
NAME_PIN = re.compile(r"^(.*?)\s*\((\d+)\)$")

# Rev A moves these two lines off the EVM (docs/04-carrier.md §4.1).
REPURPOSED = {"B2": 15, "R2": 35}


def _video_rows(text: str) -> Dict[str, Tuple[int, int, str, int]]:
    """Signal -> (gpio, header pin, EVM Data name, P1 pin) from the video table."""
    rows: Dict[str, Tuple[int, int, str, int]] = {}
    for line in text.splitlines():
        m = VIDEO_ROW.match(line)
        if m:
            rows[m.group(1)] = (int(m.group(2)), int(m.group(3)), m.group(4), int(m.group(5)))
    return rows


def _header_names(text: str) -> Dict[int, str]:
    """Header pin -> label text from the breadboard table ("GPIO54 (1)" -> {1: "GPIO54"})."""
    names: Dict[int, str] = {}
    for line in text.splitlines():
        m = BREAD_ROW.match(line)
        if not m:
            continue
        for cell in (m.group(2), m.group(3)):
            nm = NAME_PIN.match(cell.strip())
            if nm:
                names[int(nm.group(2))] = nm.group(1)
    return names


def check_against_docs(pinmap: Path) -> None:
    """Raises `DocMismatch` with every difference found."""
    text = pinmap.read_text(encoding="utf-8")
    rows = _video_rows(text)
    problems: List[str] = []
    expected = {v.signal for v in VIDEO} | set(REPURPOSED)
    if set(rows) != expected:
        problems.append(f"video table signals {sorted(rows)} != design {sorted(expected)}")
    for v in VIDEO:
        row = rows.get(v.signal)
        if row != (v.gpio, v.eth_pin, v.p1_name, v.p1_pin):
            problems.append(f"{v.signal}: doc {row} != design "
                            f"{(v.gpio, v.eth_pin, v.p1_name, v.p1_pin)}")
    for sig, pin in REPURPOSED.items():
        row = rows.get(sig)
        if row is None or row[1] != pin:
            problems.append(f"{sig}: expected on header pin {pin}, doc has {row}")
    names = _header_names(text)
    if sorted(names) != list(range(1, 41)):
        problems.append(f"breadboard table covers pins {sorted(names)}, expected 1..40")
    for pin, name in ETH_NAMES.items():
        doc = names.get(pin, "")
        if name not in doc.replace("**", "").split():
            problems.append(f"header pin {pin}: design {name!r}, doc {doc!r}")
    if problems:
        raise DocMismatch("design.py disagrees with docs/02-eth-proto-pinmap.md:\n"
                          + "\n".join(problems))
