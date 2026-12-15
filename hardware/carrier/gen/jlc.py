"""JLCPCB parts, assembly files and DFM limits for the carrier.

Why: JLCPCB assembles only parts with an LCSC number. Basic parts have no loading fee, extended
parts cost a fee per unique part. This module pins one LCSC part per (value, footprint), keeps a
dated snapshot of the JLC catalogue data, and writes the JLC BOM and CPL files.

How:
- `python3 jlc.py refresh` (or `just carrier-parts`): reads jlcsearch.tscircuit.com, a public
  mirror of the JLC catalogue, and writes ../jlc/parts.json. Needs network.
- generate.py calls `check()` offline against that snapshot and `export()` for the order files.

Policy (see .claude/skills/jlc-parts; maintainer decision 2026-12-14): JLC places basic parts
only, plus the USB-C receptacle (ALLOWED_EXTENDED): JLC has no basic USB-C. Through-hole parts
and parts marked `hand` in design.py are soldered by hand: ../hand-parts.csv lists where to buy.
"""

from __future__ import annotations

import csv
import datetime
import json
import sys
import time
import urllib.parse
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, List, Optional, Tuple, Union

ROOT = Path(__file__).resolve().parents[1]
SNAPSHOT = ROOT / "jlc" / "parts.json"
API = "https://jlcsearch.tscircuit.com/api/search"
USER_AGENT = "filmoskop-carrier/0.1"

Json = Union[str, int, float, bool, None, List["Json"], Dict[str, "Json"]]


@dataclass(frozen=True)
class Pick:
    """The chosen JLC part for one (value, footprint) pair."""

    lcsc: str
    mpn: str
    package: str  # text that must appear in the JLC package field


# (value, footprint) -> part. Chosen 2026-12-09 with jlcsearch; D1 changed to basic 2026-12-14.
PICKS: Dict[Tuple[str, str], Pick] = {
    ("5.1k", "Resistor_SMD:R_0603_1608Metric"): Pick("C23186", "0603WAF5101T5E", "0603"),
    ("100k", "Resistor_SMD:R_0603_1608Metric"): Pick("C25803", "0603WAF1003T5E", "0603"),
    ("100", "Resistor_SMD:R_0603_1608Metric"): Pick("C22775", "0603WAF1000T5E", "0603"),
    ("33", "Resistor_SMD:R_0603_1608Metric"): Pick("C23140", "0603WAF330JT5E", "0603"),
    ("100n", "Capacitor_SMD:C_0603_1608Metric"): Pick("C14663", "CC0603KRX7R9BB104", "0603"),
    ("10u", "Capacitor_SMD:C_0805_2012Metric"): Pick("C15850", "CL21A106KAYNNNE", "0805"),
    ("4.7u", "Capacitor_SMD:C_0805_2012Metric"): Pick("C1779", "CL21A475KAQNNNE", "0805"),
    ("22u 25V", "Capacitor_SMD:C_1206_3216Metric"): Pick("C12891", "CL31A226KAHNNNE", "1206"),
    ("SS34", "Diode_SMD:D_SMA"): Pick("C8678", "SS34", "SMA"),
    ("SMBJ6.5CA", "Diode_SMD:D_SMB"): Pick("C7420377", "SMBJ6.5CA", "SMB"),
    ("USB-C 5V in",
     "Connector_USB:USB_C_Receptacle_GCT_USB4125-xx-x-0190_6P_TopMnt_Horizontal"):
        Pick("C5246813", "USB4125-GF-A-0190", "SMD"),
}

# Extended parts that JLC may place. jlcsearch 2026-12-14: no basic or preferred USB-C
# receptacle exists, and a USB-C is hard to solder by hand.
ALLOWED_EXTENDED = {"C5246813"}

# Footprint libraries that JLC places (SMT). Everything else is through-hole: soldered by hand.
SMT_LIBS = ("Resistor_SMD", "Capacitor_SMD", "Diode_SMD", "Fuse", "Connector_USB")

# CPL rotation offsets added to the KiCad rotation. Source: the community table that
# yaqwsx/jlcparts users keep (as bundled in kicad-mcp-pro, 2025-04). Chip R/C: 0; SMA/SMB: 180.
# Parts not listed get 0 and must be checked in the JLC placement preview.
ROTATION_OFFSET: Dict[str, int] = {"D_SMA": 180, "D_SMB": 180}

# JLCPCB standard PCB limits (jlcpcb.com/capabilities/pcb-capabilities, as recorded in
# kicad-mcp-pro dfm_profiles/jlcpcb_standard.json). Used by pcb DFM checks.
DFM = {"min_track_mm": 0.127, "min_clearance_mm": 0.127, "min_drill_mm": 0.3,
       "min_pth_annular_ring_mm": 0.18, "copper_to_edge_mm": 0.3,
       "min_silk_line_mm": 0.15}  # silk: jlcpcb.com/capabilities "Minimum Line Width"


class JlcError(RuntimeError):
    """Part data is missing or does not match the pick."""


def is_smt(footprint: str) -> bool:
    """True if JLC should place this footprint."""
    return footprint.split(":")[0] in SMT_LIBS


def _search(term: str) -> List[Dict[str, Json]]:
    """One jlcsearch query."""
    url = API + "?" + urllib.parse.urlencode({"q": term, "limit": "10"})
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=30) as resp:  # noqa: S310 (fixed https URL)
        data = json.load(resp)
    rows = data.get("components")
    if not isinstance(rows, list):
        raise JlcError(f"jlcsearch: no 'components' list for {term!r}")
    return [r for r in rows if isinstance(r, dict)]


def refresh() -> None:
    """Fetches every pick from jlcsearch and writes the dated snapshot."""
    out: Dict[str, Json] = {}
    for pick in PICKS.values():
        rows = [r for r in _search(pick.lcsc) if f"C{r.get('lcsc')}" == pick.lcsc]
        if len(rows) != 1:
            raise JlcError(f"{pick.lcsc}: jlcsearch returned {len(rows)} exact matches")
        r = rows[0]
        out[pick.lcsc] = {"mfr": r.get("mfr"), "package": r.get("package"),
                          "is_basic": r.get("is_basic"), "is_preferred": r.get("is_preferred"),
                          "stock": r.get("stock"), "price": r.get("price"),
                          "description": r.get("description")}
        time.sleep(0.3)
    SNAPSHOT.parent.mkdir(exist_ok=True)
    doc = {"source": API, "fetched": datetime.date.today().isoformat(), "parts": out}
    SNAPSHOT.write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {SNAPSHOT} ({len(out)} parts)")


@dataclass(frozen=True)
class Line:
    """One BOM line: parts that share value, footprint and LCSC."""

    value: str
    footprint: str
    refs: Tuple[str, ...]
    pick: Optional[Pick]


def bom_lines(parts: List[Tuple[str, str, str]]) -> List[Line]:
    """Groups (ref, value, footprint) into BOM lines. SMT lines get their pick."""
    groups: Dict[Tuple[str, str], List[str]] = {}
    for ref, value, fp in parts:
        groups.setdefault((value, fp), []).append(ref)
    return [Line(v, fp, tuple(sorted(refs)), PICKS.get((v, fp)) if is_smt(fp) else None)
            for (v, fp), refs in sorted(groups.items())]


def check(parts: List[Tuple[str, str, str]]) -> List[str]:
    """Checks every SMT line against the snapshot. Returns report lines. Raises on a problem."""
    if not SNAPSHOT.exists():
        raise JlcError(f"{SNAPSHOT} missing: run `just carrier-parts`")
    snap = json.loads(SNAPSHOT.read_text(encoding="utf-8"))
    data: Dict[str, Dict[str, Json]] = snap["parts"]
    problems: List[str] = []
    report: List[str] = [f"JLC snapshot {snap['fetched']}"]
    extended = 0
    for line in bom_lines(parts):
        if not is_smt(line.footprint):
            continue
        if line.pick is None:
            problems.append(f"{line.refs}: no LCSC pick for {line.value!r} / {line.footprint}")
            continue
        d = data.get(line.pick.lcsc)
        if d is None:
            problems.append(f"{line.pick.lcsc}: not in the snapshot, run `just carrier-parts`")
            continue
        if d.get("mfr") != line.pick.mpn:
            problems.append(f"{line.pick.lcsc}: JLC says {d.get('mfr')!r}, pick says {line.pick.mpn!r}")
        if line.pick.package not in str(d.get("package")):
            problems.append(f"{line.pick.lcsc}: package {d.get('package')!r} lacks {line.pick.package!r}")
        stock = d.get("stock")
        kind = "basic" if d.get("is_basic") else ("preferred" if d.get("is_preferred") else "extended")
        if kind != "basic":
            extended += 1
            if line.pick.lcsc not in ALLOWED_EXTENDED:
                problems.append(f"{line.pick.lcsc} ({line.value}) is {kind}: JLC places basic parts "
                                f"only, plus {sorted(ALLOWED_EXTENDED)}; pick a basic part or "
                                f"mark it hand=True in design.py")
        if isinstance(stock, int) and stock < len(line.refs):
            problems.append(f"{line.pick.lcsc}: stock {stock} < {len(line.refs)} needed")
        stock_txt = str(stock) if isinstance(stock, int) else "UNKNOWN (jlcsearch has no stock)"
        report.append(f"  {line.pick.lcsc:9} {kind:9} x{len(line.refs):<2} stock {stock_txt:12} "
                      f"{line.value} {','.join(line.refs)}")
    if problems:
        raise JlcError("JLC part check failed:\n" + "\n".join(problems))
    report.append(f"  non-basic parts: {extended} (allowed: {sorted(ALLOWED_EXTENDED)})")
    return report


def export(parts: List[Tuple[str, str, str]], pos_csv: Path, out_dir: Path) -> List[str]:
    """Writes JLC BOM and CPL for SMT parts from KiCad's position file. Returns warnings."""
    out_dir.mkdir(parents=True, exist_ok=True)
    lines = [ln for ln in bom_lines(parts) if is_smt(ln.footprint)]
    with (out_dir / "carrier-bom-jlc.csv").open("w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["Comment", "Designator", "Footprint", "LCSC"])
        for ln in lines:
            if ln.pick is None:
                raise JlcError(f"{ln.refs}: SMT line without LCSC")
            w.writerow([ln.value, ",".join(ln.refs), ln.footprint.split(":")[1], ln.pick.lcsc])
    smt_refs = {r: ln.footprint for ln in lines for r in ln.refs}
    warnings: List[str] = []
    with pos_csv.open(encoding="utf-8") as f, \
            (out_dir / "carrier-cpl-jlc.csv").open("w", newline="", encoding="utf-8") as g:
        w = csv.writer(g)
        w.writerow(["Designator", "Mid X", "Mid Y", "Layer", "Rotation"])
        seen = set()
        for row in csv.DictReader(f):
            ref = row["Ref"]
            if ref not in smt_refs:
                continue
            seen.add(ref)
            fp_name = smt_refs[ref].split(":")[1]
            offset = ROTATION_OFFSET.get(fp_name)
            if offset is None and not fp_name.startswith(("R_", "C_")):
                warnings.append(f"{ref} ({fp_name}): no rotation offset, check the JLC preview")
            rot = (float(row["Rot"]) + (offset or 0)) % 360
            layer = "Top" if row["Side"] == "top" else "Bottom"
            w.writerow([ref, f"{float(row['PosX']):.4f}mm", f"{float(row['PosY']):.4f}mm",
                        layer, f"{rot:g}"])
        missing = set(smt_refs) - seen
        if missing:
            raise JlcError(f"position file lacks SMT parts {sorted(missing)}")
    return warnings


if __name__ == "__main__":
    if sys.argv[1:] != ["refresh"]:
        print("usage: jlc.py refresh", file=sys.stderr)
        sys.exit(2)
    try:
        refresh()
    except JlcError as err:
        print(f"error: {err}", file=sys.stderr)
        sys.exit(1)
