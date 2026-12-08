# Carrier rev A (KiCad 10)

The board that holds the DLPDLCR2000EVM on top and the Waveshare ESP32-P4-ETH below.
Requirements and sources: `docs/04-carrier.md`.

## Files
- `carrier.kicad_sch`, `carrier.kicad_pcb`, `carrier.kicad_pro`: the KiCad project.
- `lib/carrier.kicad_sym`: EVM P1, EVM P2 and ETH header symbols with pin names.
- `lib/carrier.pretty/`: `BBB_Socket_2x23` (BeagleBone P8/P9 numbering), `ESP32-P4-ETH_Socket`
  (two 1x20 sockets and 4 M2 holes), `EVM_Standoff_M2.5`.
- `gen/`: the generator. `design.py` holds every part, net and position.
- `build/` (ignored): ERC and DRC reports, the exported netlist.

## Regenerate
```sh
just carrier
```
The generator writes the schematic, exports its netlist with `kicad-cli`, compares the netlist
with `design.py`, builds the board from that netlist with KiCad's Python (`pcbnew`), routes it
with Freerouting (`gen/route.py`) and runs DRC with the schematic parity check. It also compares the pin tables with
`docs/02-eth-proto-pinmap.md`. Any difference fails.

The routing step needs Java 21+ and Freerouting (`just bootstrap` downloads it).

**The generator overwrites the schematic and the board.** Pins and nets change only in
`design.py`. Once the board is routed by hand, stop regenerating the `.kicad_pcb`: use
"Update PCB from Schematic" in KiCad instead.

## State
- Schematic: complete for rev A, ERC clean.
- Board: routed by Freerouting, DRC clean (no errors, no warnings), matches the schematic.
  Layers: F.Cu / In1 GND plane / In2 signals / B.Cu, GND pours on F.Cu and B.Cu. Every SMD
  GND pad has a stitching via into In1. Power nets 1 mm, +3V3 0.5 mm, signals 0.2 mm
  (`gen/rules.py`).
- Placement is a draft: top side has only the EVM sockets; the ETH, connectors and every SMD
  part are on the bottom (one-side JLC assembly).
- JLC: SMT parts have LCSC picks (`gen/jlc.py`), checked against `jlc/parts.json`
  (`just carrier-parts` refreshes it). JLC DFM check: `gen/dfm.py`.
- Order package (candidate, needs human review): `build/jlc/` with Gerbers, drill, BOM, CPL.
- Agent skills for this board: `.claude/skills/carrier-pcb`, `jlc-parts`, `jlc-release`.
