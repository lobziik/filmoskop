#!/usr/bin/env bash
# Installs the pinned host tools into ./.tools so the project does not depend
# on whatever happens to be installed globally. Re-running is safe: cargo
# skips tools that are already at the requested version.
#
# Not installed here (fetched automatically on first firmware build):
#   - Rust nightly + rust-src: rustup, from rust-toolchain.toml
#   - ESP-IDF and its GCC/Python env: esp-idf-sys, into firmware/.embuild
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS="$ROOT/.tools"

# name version — keep in sync with docs/notes/toolchain.md
TOOL_VERSIONS=(
  "ldproxy 0.3.5"
  "espflash 4.7.0"
)

for bin in rustup cargo python3 cmake ninja git; do
  command -v "$bin" >/dev/null || {
    echo "error: '$bin' not found in PATH. Install it first (see docs/notes/toolchain.md)." >&2
    exit 1
  }
done

cd "$ROOT"
rustup toolchain install   # reads rust-toolchain.toml

for entry in "${TOOL_VERSIONS[@]}"; do
  read -r name version <<<"$entry"
  cargo install --locked --root "$TOOLS" "$name" --version "$version"
done

echo
echo "Tools installed into $TOOLS/bin:"
ls "$TOOLS/bin"
