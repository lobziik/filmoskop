---
name: carrier-pcb
description: Change, check or review the Filmoskop carrier board (hardware/carrier, KiCad 10). Use for any edit to parts, nets, placement, routing rules or footprints of the carrier, and for reading ERC/DRC/DFM failures from `just carrier`.
---

# Carrier PCB

The carrier is generated in four variants, `hardware/carrier/<2|4>layer-eth<0|180>`, from one
schematic. `hardware/carrier/gen/design.py` is the only place for parts, nets and positions. Requirements and hardware sources: `docs/04-carrier.md`.

## Change something
1. Edit `design.py` (parts, nets, placement), `rules.py` (net classes, rules),
   `footprints.py` (project footprints) or `jlc.py` (LCSC picks).
2. A pin or net change starts in `docs/02-eth-proto-pinmap.md` or `docs/04-carrier.md`.
   `check.py` compares `design.py` with docs/02 and fails on drift.
3. Run `just carrier` (all variants) or `just carrier-one <2|4> <0|180>` (one variant).
   It stops at the first failed gate. Routing takes minutes.
4. Look at the result before you report: `kicad-cli pcb render --side bottom|top`, or ask
   the maintainer to open the project (KiCad GUI, Alt+3 for 3D).

## Gates in `just carrier` (all must pass)
- docs/02 pin tables = `design.py`.
- JLC snapshot: every SMT part has an LCSC pick with matching MPN, package and stock.
- ERC: no violation of any severity.
- Netlist exported by `kicad-cli` = `design.py`, net by net.
- Placement asserts: EVM header pins on the BBB grid (SRM fig. 70), ETH pins on the
  Waveshare drawing; only chip R/C under the ETH.
- Freerouting: zero unrouted connections in KiCad's own connectivity after import (Freerouting's
  own "complete" can still import with gaps).
- DRC: no error, no warning, no unrouted item, no schematic parity problem. DRC also reads
  `<variant>/carrier.kicad_dru`: the vendored kicad-druid JLCPCB rules (`jlc/drc/`) plus
  `rules.PROJECT_DRU` (JLC recommended values).
- JLC DFM (`dfm.py`): track, drill, PTH annular ring, silkscreen line width.

## Triage rules
- Never add a DRC exclusion or lower a rule only to pass a gate. If a rule is wrong, change it
  in `rules.py` with a reason and a source, and say so in the report.
- Fix the cause, not the symptom: a courtyard overlap means a placement change in `design.py`.
- KiCad GUI and `kicad-cli` can disagree. The GUI rewrites `carrier.kicad_pro`; if classes
  vanish, compare its format with `rules.NETCLASS_KEYS` first.
- Freerouting does not know every KiCad rule (copper-to-edge, for example). A DRC failure
  right after routing often means a rule that Freerouting ignores.

## Review checklist (beyond the gates)
- Connectors: the mating side faces out of the board edge or the case opening (USB-C J4,
  JST J5-J10). An electrical pass never overrides a mechanical fail.
- Decoupling: each capacitor sits next to the pin it serves and connects to the right nets
  (C4/C5 at P2.3 VINTF on +3V3/GND).
- Power path widths and copper around VBUS_IN, 5V_SW, +5V, VSYS (EVM needs up to 3 A).
- Clearance to the EVM standoffs and the ETH M2 screws.
- Report placement, aesthetics and silkscreen notes as advice, not as blockers.

## Report
Separate: gates passed (with numbers), what you changed, assumptions, and
"needs a hardware check: <what and how>". Never call the board ready for production:
the best state is "candidate after human review".
