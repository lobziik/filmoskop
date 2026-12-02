#!/usr/bin/env python3
"""Structure checks that clippy cannot do. `just check` runs this script.

1. The lint tables in Cargo.toml and firmware/Cargo.toml are the same,
   except FIRMWARE_OVERRIDES.
2. Only one place permits unsafe code: `mod ffi;` in firmware/src/main.rs.
3. All crates use the workspace lints.

Usage: python3 scripts/check_lints.py
"""

import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
FIRMWARE_OVERRIDES = {("rust", "unsafe_code"): "deny"}  # #[expect] cannot override forbid.
# Search the whole file: rustfmt can put the attribute on more than one line.
UNSAFE_GATE = re.compile(r"\b(?:expect|allow)\s*\(\s*unsafe_code\b")
FFI_GATE = re.compile(r"#\[expect\(\s*unsafe_code\b[^\]]*\)\]\s*mod ffi;")

errors: list[str] = []


def load(p: pathlib.Path) -> dict:
    with p.open("rb") as f:
        return tomllib.load(f)


host = load(ROOT / "Cargo.toml")["workspace"]["lints"]
fw_path = ROOT / "firmware" / "Cargo.toml"
if fw_path.exists():
    fw = load(fw_path).get("workspace", {}).get("lints", {})
    for group in sorted(set(host) | set(fw)):
        for name in sorted(set(host.get(group, {})) | set(fw.get(group, {}))):
            want = FIRMWARE_OVERRIDES.get((group, name), host.get(group, {}).get(name))
            got = fw.get(group, {}).get(name)
            if want != got:
                errors.append(f"lint drift [{group}] {name}: host={want!r} firmware={got!r}")

gates = []
for rs in ROOT.rglob("*.rs"):
    if "target" in rs.parts or ".embuild" in rs.parts:
        continue
    text = rs.read_text(encoding="utf-8")
    for m in UNSAFE_GATE.finditer(text):
        gates.append((rs.relative_to(ROOT).as_posix(), text.count("\n", 0, m.start()) + 1))
main_rs = ROOT / "firmware" / "src" / "main.rs"
if gates and (
    len(gates) > 1
    or gates[0][0] != "firmware/src/main.rs"
    or not FFI_GATE.search(main_rs.read_text(encoding="utf-8"))
):
    errors.append("unsafe must be unlocked only once, with #[expect(unsafe_code, ...)] on "
                  "`mod ffi;` in firmware/src/main.rs. Found: "
                  + ", ".join(f"{f}:{n}" for f, n in gates))

for manifest in [*ROOT.glob("crates/*/Cargo.toml"), fw_path]:
    if manifest.exists() and load(manifest).get("lints", {}).get("workspace") is not True:
        errors.append(f"{manifest.relative_to(ROOT)}: missing `[lints] workspace = true`")

if errors:
    print("check_lints: FAIL", *errors, sep="\n  ", file=sys.stderr)
    sys.exit(1)
print("check_lints: ok")
