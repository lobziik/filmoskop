"""Generates the carrier KiCad project and checks it.

Why: the carrier is mostly connector-to-connector wiring. A script keeps it equal to
docs/02-eth-proto-pinmap.md and docs/04-carrier.md, and the checks fail loudly on any drift.

How: `just carrier` (or `python3 hardware/carrier/gen/generate.py`). Steps:
1. Write the symbol library, the ETH footprint, the schematic and the project tables.
2. Run `kicad-cli sch erc`: any error or warning fails.
3. Export the netlist with `kicad-cli` and compare it with `design.py`, net by net.
4. Build the board with KiCad's own Python (`pcb.py`) from that netlist.
5. Route with Freerouting (`route.py`): GND stitching vias, autoroute, GND pours.
6. Run DRC with the schematic parity check: any violation or unrouted connection fails.
"""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path
from typing import Dict, List, Tuple

import design
import footprints
import jlc
import rules
import schematic
from check import DocMismatch, check_against_docs
from sexpr import parse

ROOT = Path(__file__).resolve().parents[1]
KICAD = Path("/Applications/KiCad/KiCad.app/Contents")
KICAD_CLI = KICAD / "MacOS" / "kicad-cli"
KICAD_PY = KICAD / "Frameworks/Python.framework/Versions/3.9/bin/python3"
BUILD = ROOT / "build"
FREEROUTING = ROOT.parents[1] / ".tools" / "freerouting" / "freerouting-2.1.0.jar"


class GenError(RuntimeError):
    """A generation or check step failed."""


def run(cmd: List[str]) -> None:
    """Runs `cmd`. Raises `GenError` with its output if it fails."""
    res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if res.returncode != 0:
        raise GenError(f"{' '.join(cmd)} failed ({res.returncode}):\n{res.stdout}{res.stderr}")


def write_project() -> None:
    """Writes the project file and the library tables."""
    lib = ROOT / "lib"
    (ROOT / "sym-lib-table").write_text(
        '(sym_lib_table\n\t(version 7)\n\t(lib (name "carrier")(type "KiCad")'
        '(uri "${KIPRJMOD}/lib/carrier.kicad_sym")(options "")(descr "Filmoskop carrier"))\n)\n',
        encoding="utf-8")
    (ROOT / "fp-lib-table").write_text(
        '(fp_lib_table\n\t(version 7)\n\t(lib (name "carrier")(type "KiCad")'
        '(uri "${KIPRJMOD}/lib/carrier.pretty")(options "")(descr "Filmoskop carrier"))\n)\n',
        encoding="utf-8")
    (ROOT / "carrier.kicad_pro").write_text(json.dumps(rules.project(), indent=2) + "\n",
                                            encoding="utf-8")
    footprints.write(lib / "carrier.pretty")


def erc(sch: Path) -> None:
    """Runs ERC. Any violation fails."""
    report = BUILD / "erc.json"
    run([str(KICAD_CLI), "sch", "erc", "--format", "json", "--severity-all", "-o", str(report),
         str(sch)])
    data = json.loads(report.read_text(encoding="utf-8"))
    found = [v for sheet in data["sheets"] for v in sheet["violations"]]
    if found:
        lines = [f"- {v['severity']}: {v['description']} "
                 f"{[i['description'] for i in v['items']]}" for v in found]
        raise GenError("ERC found problems:\n" + "\n".join(lines))


def netlist(sch: Path) -> Path:
    """Exports the netlist. Returns its path."""
    out = BUILD / "carrier.net"
    run([str(KICAD_CLI), "sch", "export", "netlist", "--format", "kicadsexpr", "-o", str(out),
         str(sch)])
    return out


def read_nets(net_file: Path) -> Dict[str, List[Tuple[str, str]]]:
    """Net name -> sorted (ref, pin) from a KiCad netlist. Single-pin `unconnected-` nets are dropped."""
    root = parse(net_file.read_text(encoding="utf-8"))
    nets: Dict[str, List[Tuple[str, str]]] = {}
    for net in root.child("nets").children("net"):
        name = str(net.child("name")[1])
        nodes = sorted((str(n.child("ref")[1]), str(n.child("pin")[1])) for n in net.children("node"))
        if name.startswith("unconnected-"):
            continue
        nets[name.lstrip("/")] = nodes
    return nets


def compare(expected: Dict[str, List[Tuple[str, str]]], got: Dict[str, List[Tuple[str, str]]]) -> None:
    """Fails if the KiCad netlist differs from the design table."""
    problems: List[str] = []
    for name in sorted(set(expected) | set(got)):
        e, g = expected.get(name), got.get(name)
        if e != g:
            problems.append(f"net {name}: design {e} != schematic {g}")
    if problems:
        raise GenError("netlist differs from design.py:\n" + "\n".join(problems))


def drc(pcb: Path) -> None:
    """Runs DRC with the schematic parity check.

    Fails on any violation (error or warning), any unrouted connection and any parity problem.
    """
    report = BUILD / "drc.json"
    run([str(KICAD_CLI), "pcb", "drc", "--format", "json", "--severity-all",
         "--schematic-parity", "-o", str(report), str(pcb)])
    data = json.loads(report.read_text(encoding="utf-8"))
    found = data["violations"] + data["unconnected_items"] + data["schematic_parity"]
    if found:
        lines = [f"- {v['severity']} {v['type']}: {[i['description'] for i in v['items']]}"
                 for v in found]
        raise GenError(f"DRC found {len(found)} problems:\n" + "\n".join(lines))
    print("DRC OK: no errors, no warnings, fully routed, matches the schematic")


GERBER_LAYERS = ("F.Cu,In1.Cu,In2.Cu,B.Cu,F.Paste,B.Paste,F.Silkscreen,B.Silkscreen,"
                 "F.Mask,B.Mask,Edge.Cuts")


def fab_package(pcb: Path, bom_parts: List[Tuple[str, str, str]]) -> Path:
    """Writes Gerbers, drill files (zipped), the JLC BOM and the JLC CPL into build/jlc."""
    out = BUILD / "jlc"
    gerb = out / "gerbers"
    if out.exists():
        shutil.rmtree(out)
    gerb.mkdir(parents=True)
    run([str(KICAD_CLI), "pcb", "export", "gerbers", "--layers", GERBER_LAYERS,
         "--subtract-soldermask", "-o", str(gerb), str(pcb)])
    run([str(KICAD_CLI), "pcb", "export", "drill", "--format", "excellon", "--drill-origin",
         "plot", "--excellon-units", "mm", "-o", f"{gerb}/", str(pcb)])
    files = sorted(p for p in gerb.iterdir() if p.is_file())
    if not any(p.suffix == ".drl" for p in files) or len(files) < 12:
        raise GenError(f"fab export incomplete in {gerb}: {[p.name for p in files]}")
    with zipfile.ZipFile(out / "carrier-gerbers.zip", "w", zipfile.ZIP_DEFLATED) as z:
        for p in files:
            z.write(p, p.name)
    pos = BUILD / "carrier-pos.csv"
    run([str(KICAD_CLI), "pcb", "export", "pos", "--format", "csv", "--units", "mm",
         "--side", "both", "--use-drill-file-origin", "-o", str(pos), str(pcb)])
    for warning in jlc.export(bom_parts, pos, out):
        print(f"CPL: {warning}")
    return out


def main() -> int:
    """Generates and checks everything. Returns the process exit code."""
    BUILD.mkdir(exist_ok=True)
    parts = design.parts()
    bom_parts = [(p.ref, p.value, p.footprint) for p in parts if p.in_bom]
    for line in jlc.check(bom_parts):
        print(line)
    check_against_docs(ROOT.parents[1] / "docs" / "02-eth-proto-pinmap.md")
    write_project()
    sch = schematic.build(parts, ROOT)
    erc(sch)
    net_file = netlist(sch)
    compare(design.nets_of(parts), read_nets(net_file))
    print(f"schematic OK: {len(parts)} parts, {len(design.nets_of(parts))} nets, ERC clean")
    run([str(KICAD_PY), "-I", str(Path(__file__).with_name("pcb.py")), str(ROOT), str(net_file)])
    if not FREEROUTING.exists():
        raise GenError(f"{FREEROUTING} not found: run `just bootstrap`")
    if shutil.which("java") is None:
        raise GenError("java not found in PATH: Freerouting needs Java 21 or newer")
    run([str(KICAD_PY), "-I", str(Path(__file__).with_name("route.py")), str(ROOT),
         str(FREEROUTING)])
    drc(ROOT / "carrier.kicad_pcb")
    run([str(KICAD_PY), "-I", str(Path(__file__).with_name("dfm.py")),
         str(ROOT / "carrier.kicad_pcb")])
    print("JLC DFM OK")
    out = fab_package(ROOT / "carrier.kicad_pcb", bom_parts)
    print(f"fab package: {out} (candidate, needs human review and the JLC previews)")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (GenError, DocMismatch, jlc.JlcError) as err:
        print(f"error: {err}", file=sys.stderr)
        sys.exit(1)
