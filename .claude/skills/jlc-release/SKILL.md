---
name: jlc-release
description: Prepare or check a JLCPCB order package (Gerbers, drill, BOM, CPL) for the Filmoskop carrier. Use when the maintainer asks to order, export fab files or check the package; never upload or order yourself.
---

# JLC release

`just carrier` writes one package per variant into `hardware/carrier/<N>layer-eth<rot>/build/jlc/`
after all gates pass. Ask which variant the order is for:
- `carrier-<N>layer-gerbers.zip`: copper, mask, paste, silkscreen, edge, Excellon drill;
- `carrier-bom-jlc.csv`: Comment, Designator, Footprint, LCSC (SMT parts only);
- `carrier-cpl-jlc.csv`: Designator, Mid X, Mid Y, Layer, Rotation (origin: lower left board
  corner; rotation offsets from `jlc.ROTATION_OFFSET`).

## Before you hand it over
1. `just carrier-parts`, then `just carrier`: snapshot fresh, all gates green.
2. Read the CPL warnings: parts without a known rotation offset (the USB-C) must be checked
   in JLC's placement preview.
3. All SMT parts are on the bottom side: the order needs "assembly side: bottom".
4. Hand-soldered parts (through-hole, and SMD marked `hand` in design.py) are not in the BOM:
   `hardware/carrier/hand-parts.csv` lists them with Czech shops.
5. Open `docs/04-carrier.md` §6 and list every open `TODO(hw)`. Mechanical items (EVM grid,
   ETH row orientation, connector direction) block an order until the maintainer confirms them.

## Report
Return: gate results, artifact list with paths, CPL warnings, hand-solder list, open
`TODO(hw)` items, and the verdict `blocked` or `candidate after human review`.
Ordering, uploading and paying are the maintainer's actions.
