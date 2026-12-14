---
name: jlc-parts
description: Pick or change JLCPCB (LCSC) parts for the Filmoskop carrier. Use when a part, value or footprint changes on hardware/carrier, when the JLC snapshot is old, or when the JLC check in `just carrier` fails.
---

# JLC parts

Picks live in `hardware/carrier/gen/jlc.py` (`PICKS`, keyed by value and footprint). Catalogue
data lives in `hardware/carrier/jlc/parts.json`, a dated snapshot. `just carrier` checks the
picks against the snapshot offline.

## Pick a part
1. Search jlcsearch.tscircuit.com (public, no key; a mirror of the JLC catalogue):
   - passives: `/resistors/list.json?package=0603&resistance=5100`,
     `/capacitors/list.json?package=0805&capacitance=1e-5`;
   - anything: `/api/search?q=<MPN or LCSC>&limit=10`.
   Send a generic User-Agent; no project or personal data in queries.
2. JLC places basic parts only, plus `jlc.ALLOWED_EXTENDED` (the USB-C; maintainer decision
   2026-12-14). No basic part: mark it `hand=True` in design.py and add a row to
   `hardware/carrier/hand-parts.csv` (Czech shops); `just carrier` checks both.
3. The JLC package must match the KiCad footprint exactly (body size and pin layout). For
   connectors, compare the KiCad footprint name with the MPN (for example
   `USB_C_Receptacle_GCT_USB4125-xx-x-0190_6P` = `USB4125-GF-A-0190`).
4. Ratings: capacitor voltage at least 2x the rail for ceramics (DC bias), fuse hold current
   from a measured current, not a guess. If the current is not measured, keep the value with
   a `TODO(hw)` and say so.
5. Add the pick to `PICKS`, run `just carrier-parts` (network), then `just carrier`.

## Rules
- Through-hole parts (sockets, XH/PH connectors, headers) are soldered by hand: no LCSC pick.
- Never invent an LCSC number or an MPN. Copy them from the search result.
- If jlcsearch has no stock value, the check prints "UNKNOWN". Report it; do not treat it as
  in stock.
- Refresh the snapshot before an order and commit it with its date.
