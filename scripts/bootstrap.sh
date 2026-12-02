#!/usr/bin/env bash
# Install the pinned host tools into .tools/. The build then does not use the global tool versions.
# You can run it again: cargo skips installed versions.
# ESP-IDF is not installed here. The first firmware build downloads it.
#
# Usage: scripts/bootstrap.sh (or: just bootstrap)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS="$ROOT/.tools"

# When you change a version, also change docs/notes/toolchain.md.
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
rustup toolchain install   # Uses rust-toolchain.toml.

for entry in "${TOOL_VERSIONS[@]}"; do
  read -r name version <<<"$entry"
  cargo install --locked --root "$TOOLS" "$name" --version "$version"
done

echo
echo "Tools installed into $TOOLS/bin:"
ls "$TOOLS/bin"
