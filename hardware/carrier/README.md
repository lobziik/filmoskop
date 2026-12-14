# Carrier rev A (KiCad 10)

The board that holds the DLPDLCR2000EVM on top and the Waveshare ESP32-P4-ETH below.
Requirements and sources: `docs/04-carrier.md`.

## Files
- `<N>layer-eth<rot>/`: four KiCad projects from the same schematic (`carrier.kicad_pro`):
  2 or 4 copper layers; ETH USB-C end at the right edge (`eth0`) or at the left edge (`eth180`).
  2 layers: F.Cu/B.Cu with GND pours. 4 layers: In1 and In2 are GND planes, signals on F.Cu/B.Cu only.
- `lib/carrier.kicad_sym`: EVM P1, EVM P2 and ETH header symbols with pin names.
- `lib/carrier.pretty/`: `BBB_Socket_2x23` (BeagleBone P8/P9 numbering), `ESP32-P4-ETH_Socket`
  (two 1x20 sockets and 4 M2 holes), `EVM_Standoff_M2.5`.
- `gen/`: the generator. `design.py` holds every part, net and position.
- `<variant>/build/` (ignored): reports, netlist, routing logs, the JLC order package.

## Regenerate
```sh
just carrier
```
The generator writes the schematic, exports its netlist with `kicad-cli`, compares the netlist
with `design.py`, builds the board from that netlist with KiCad's Python (`pcbnew`), routes it
with Freerouting (`gen/route.py`) and runs DRC with the schematic parity check. It also compares the pin tables with
`docs/02-eth-proto-pinmap.md`. Any difference fails.

The routing step needs Java 25+ and Freerouting 2.6.0 (`just bootstrap` downloads it and links the Java as `.tools/bin/freerouting-java`).

**The generator overwrites the schematic and the board.** Pins and nets change only in
`design.py`. Once the board is routed by hand, stop regenerating the `.kicad_pcb`: use
"Update PCB from Schematic" in KiCad instead.

## State
- Schematic: complete for rev A, ERC clean.
- Boards: routed by Freerouting, each attempt checked with KiCad's own connectivity; DRC
  clean (no errors, no warnings) with the JLC rules (`jlc/drc/`, written into
  `<variant>/carrier.kicad_dru`), matches the schematic. Power nets 1 mm, +3V3 0.5 mm,
  signals 0.15 mm, clearance 0.2 mm (`gen/rules.py`). 4-layer: every SMD GND pad has a stitching via into
  the In1/In2 planes, every signal via has a GND via within 2 mm (`gen/route.py`).
- Placement is a draft: top side has only the EVM sockets; the ETH, connectors and every SMD
  part are on the bottom (one-side JLC assembly).
- JLC: SMT parts have LCSC picks (`gen/jlc.py`), checked against `jlc/parts.json`
  (`just carrier-parts` refreshes it). JLC DFM check: `gen/dfm.py`.
- Order package per variant (candidate, needs human review): `<variant>/build/jlc/`.
- Agent skills for this board: `.claude/skills/carrier-pcb`, `jlc-parts`, `jlc-release`.
