# JLCPCB DRC rules (vendored)

Source: https://github.com/Cimos/kicad-druid, commit `8af046d` (2026-09-04), MIT license
(`LICENSE`). Files are copied without change:

| File here               | File upstream                  | Variant                          |
|-------------------------|--------------------------------|----------------------------------|
| `JLCPCB-2L-1oz.kicad_dru` | `JLCPCB/JLCPCB-2L-1oz.kicad_dru` | 2 layers, 1 oz                   |
| `JLCPCB-4L-1oz.kicad_dru` | `JLCPCB/JLCPCB.kicad_dru`        | 4 layers, 1 oz outer / 0.5 oz inner |

`gen/rules.py` writes `<variant>/carrier.kicad_dru` = the upstream file for the layer count +
the project rules (JLC recommended values that are stricter than the upstream minimums).
DRC in `just carrier` (and the KiCad GUI) reads that file.

Do not edit these files. To update: copy the new upstream files, change the commit above,
run `just carrier`.
