"""Generates one carrier KiCad project variant and checks it.

Why: the carrier is mostly connector-to-connector wiring. A script keeps it equal to
docs/02-eth-proto-pinmap.md and docs/04-carrier.md, and the checks fail loudly on any drift.

How: `just carrier` builds all four variants, or
`python3 hardware/carrier/gen/generate.py --layers 2|4 --eth-rot 0|180`.
Output: hardware/carrier/<N>layer-eth<rot>/.
The schematic is the same in all variants; the libraries are shared (hardware/carrier/lib). Steps:
1. Check the JLC snapshot and docs/02; write the libraries, the schematic, the project tables.
2. Run `kicad-cli sch erc`: any error or warning fails.
3. Export the netlist with `kicad-cli` and compare it with `design.py`, net by net.
4. Build the board with KiCad's own Python (`pcb.py`) from that netlist.
5. Route with Freerouting (`route.py`), then pour GND.
6. Run DRC with the schematic parity check and the JLC rules (carrier.kicad_dru, rules.py):
   any violation or unrouted connection fails.
7. Run the JLC DFM check (`dfm.py`) and write the JLC order package into <variant>/build/jlc.
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import zipfile
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, List, Tuple

import design
import footprints
import handparts
import jlc
import rules
import schematic
from check import DocMismatch, check_against_docs
from sexpr import parse

BASE = Path(__file__).resolve().parents[1]
LIB = BASE / "lib"
REPO = BASE.parents[1]
KICAD = Path("/Applications/KiCad/KiCad.app/Contents")
KICAD_CLI = KICAD / "MacOS" / "kicad-cli"
KICAD_PY = KICAD / "Frameworks/Python.framework/Versions/3.9/bin/python3"
FREEROUTING = REPO / ".tools" / "freerouting" / "freerouting-2.6.0.jar"  # scripts/bootstrap.sh
FREEROUTING_JAVA = REPO / ".tools" / "bin" / "freerouting-java"  # Java 25+, scripts/bootstrap.sh
HAND_CSV = BASE / "hand-parts.csv"
COPPER = {2: "F.Cu,B.Cu", 4: "F.Cu,In1.Cu,In2.Cu,B.Cu"}
FAB_LAYERS = ",F.Paste,B.Paste,F.Silkscreen,B.Silkscreen,F.Mask,B.Mask,Edge.Cuts"


class GenError(RuntimeError):
    """A generation or check step failed."""


@dataclass(frozen=True)
class Variant:
    """One board variant: copper layer count, ETH rotation and its folders.

    `eth_rot` 0: the ETH USB-C end at the right board edge (+X). 180: at the left edge.
    """

    layers: int
    eth_rot: int

    @property
    def name(self) -> str:
        """Folder and file name part, for example "2layer-eth0"."""
        return f"{self.layers}layer-eth{self.eth_rot}"

    @property
    def root(self) -> Path:
        """The KiCad project folder."""
        return BASE / self.name

    @property
    def build(self) -> Path:
        """Reports, netlist, routing files and the order package (not committed)."""
        return self.root / "build"

    @property
    def pcb(self) -> Path:
        """The board file."""
        return self.root / "carrier.kicad_pcb"


def run(cmd: List[str]) -> None:
    """Runs `cmd`. Raises `GenError` with its output if it fails."""
    res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if res.returncode != 0:
        raise GenError(f"{' '.join(cmd)} failed ({res.returncode}):\n{res.stdout}{res.stderr}")


def write_project(v: Variant) -> None:
    """Writes the project file, the JLC rule file, the library tables and the shared footprints."""
    v.root.mkdir(exist_ok=True)
    for kind, uri in (("sym", "carrier.kicad_sym"), ("fp", "carrier.pretty")):
        (v.root / f"{kind}-lib-table").write_text(
            f'({kind}_lib_table\n\t(version 7)\n\t(lib (name "carrier")(type "KiCad")'
            f'(uri "${{KIPRJMOD}}/../lib/{uri}")(options "")(descr "Filmoskop carrier"))\n)\n',
            encoding="utf-8")
    (v.root / "carrier.kicad_pro").write_text(json.dumps(rules.project(), indent=2) + "\n",
                                              encoding="utf-8")
    (v.root / "carrier.kicad_dru").write_text(rules.dru(v.layers), encoding="utf-8")
    footprints.write(LIB / "carrier.pretty")


def erc(v: Variant, sch: Path) -> None:
    """Runs ERC. Any violation fails."""
    report = v.build / "erc.json"
    run([str(KICAD_CLI), "sch", "erc", "--format", "json", "--severity-all", "-o", str(report),
         str(sch)])
    data = json.loads(report.read_text(encoding="utf-8"))
    found = [x for sheet in data["sheets"] for x in sheet["violations"]]
    if found:
        lines = [f"- {x['severity']}: {x['description']} "
                 f"{[i['description'] for i in x['items']]}" for x in found]
        raise GenError("ERC found problems:\n" + "\n".join(lines))


def netlist(v: Variant, sch: Path) -> Path:
    """Exports the netlist. Returns its path."""
    out = v.build / "carrier.net"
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


def drc(v: Variant) -> None:
    """Runs DRC with the schematic parity check.

    Fails on any violation (error or warning), any unrouted connection and any parity problem.
    """
    report = v.build / "drc.json"
    run([str(KICAD_CLI), "pcb", "drc", "--format", "json", "--severity-all",
         "--schematic-parity", "-o", str(report), str(v.pcb)])
    data = json.loads(report.read_text(encoding="utf-8"))
    found = data["violations"] + data["unconnected_items"] + data["schematic_parity"]
    if found:
        lines = [f"- {x['severity']} {x['type']}: {[i['description'] for i in x['items']]}"
                 for x in found]
        raise GenError(f"DRC found {len(found)} problems:\n" + "\n".join(lines))
    print("DRC OK: no errors, no warnings, fully routed, matches the schematic")


def fab_package(v: Variant, bom_parts: List[Tuple[str, str, str]]) -> Path:
    """Writes Gerbers, drill files (zipped), the JLC BOM and the JLC CPL into build/jlc."""
    out = v.build / "jlc"
    gerb = out / "gerbers"
    if out.exists():
        shutil.rmtree(out)
    gerb.mkdir(parents=True)
    run([str(KICAD_CLI), "pcb", "export", "gerbers", "--layers", COPPER[v.layers] + FAB_LAYERS,
         "--subtract-soldermask", "-o", str(gerb), str(v.pcb)])
    run([str(KICAD_CLI), "pcb", "export", "drill", "--format", "excellon", "--drill-origin",
         "plot", "--excellon-units", "mm", "-o", f"{gerb}/", str(v.pcb)])
    files = sorted(p for p in gerb.iterdir() if p.is_file())
    if not any(p.suffix == ".drl" for p in files) or len(files) < 8 + v.layers:
        raise GenError(f"fab export incomplete in {gerb}: {[p.name for p in files]}")
    with zipfile.ZipFile(out / f"carrier-{v.name}-gerbers.zip", "w",
                         zipfile.ZIP_DEFLATED) as z:
        for p in files:
            z.write(p, p.name)
    pos = v.build / "carrier-pos.csv"
    run([str(KICAD_CLI), "pcb", "export", "pos", "--format", "csv", "--units", "mm",
         "--side", "both", "--use-drill-file-origin", "-o", str(pos), str(v.pcb)])
    for warning in jlc.export(bom_parts, pos, out):
        print(f"CPL: {warning}")
    return out


def main(v: Variant) -> int:
    """Generates and checks one variant. Returns the process exit code."""
    print(f"== variant {v.name}: {v.root}")
    v.build.mkdir(parents=True, exist_ok=True)
    parts = design.parts()
    # JLC places only in-BOM parts that are fitted and not marked for hand soldering.
    bom_parts = [(p.ref, p.value, p.footprint) for p in parts
                 if p.in_bom and not p.hand and not p.dnp]
    handparts.check(parts, HAND_CSV)
    for line in jlc.check(bom_parts):
        print(line)
    check_against_docs(REPO / "docs" / "02-eth-proto-pinmap.md")
    write_project(v)
    sch = schematic.build(parts, v.root, LIB)
    erc(v, sch)
    net_file = netlist(v, sch)
    compare(design.nets_of(parts), read_nets(net_file))
    print(f"schematic OK: {len(parts)} parts, {len(design.nets_of(parts))} nets, ERC clean")
    gen = Path(__file__).resolve().parent
    run([str(KICAD_PY), "-I", str(gen / "pcb.py"), str(v.root), str(net_file), str(v.layers),
         str(v.eth_rot)])
    for tool in (FREEROUTING, FREEROUTING_JAVA):
        if not tool.exists():
            raise GenError(f"{tool} not found: run `just bootstrap`")
    run([str(KICAD_PY), "-I", str(gen / "route.py"), str(v.root), str(FREEROUTING_JAVA),
         str(FREEROUTING), str(v.layers)])
    drc(v)
    run([str(KICAD_PY), "-I", str(gen / "dfm.py"), str(v.pcb)])
    print("JLC DFM OK")
    out = fab_package(v, bom_parts)
    print(f"fab package: {out} (candidate, needs human review and the JLC previews)")
    return 0


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description="Generate one carrier variant")
    ap.add_argument("--layers", type=int, choices=(2, 4), required=True)
    ap.add_argument("--eth-rot", type=int, choices=(0, 180), required=True,
                    help="0: ETH USB-C end at the right board edge; 180: at the left edge")
    args = ap.parse_args()
    try:
        sys.exit(main(Variant(args.layers, args.eth_rot)))
    except (GenError, DocMismatch, jlc.JlcError, handparts.HandPartsError) as err:
        print(f"error: {err}", file=sys.stderr)
        sys.exit(1)
