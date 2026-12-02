#!/usr/bin/env bash
# Install the pinned host tools into .tools/. The build then does not use the global tool versions.
# Python comes from pyenv (version in .python-version). pyenv shims also work for cargo and the IDE outside just.
# You can run it again: cargo and pyenv skip installed versions.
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
  "typos-cli 1.53.0"
  "cargo-deny 0.22.2"
  "cargo-mutants 27.1.0"
)

for bin in rustup cargo pyenv cmake ninja git just; do
  command -v "$bin" >/dev/null || {
    echo "error: '$bin' not found in PATH. Install it first (see docs/notes/toolchain.md)." >&2
    exit 1
  }
done

cd "$ROOT"
rustup toolchain install   # Uses rust-toolchain.toml.

pyenv install --skip-existing   # Uses .python-version.

for entry in "${TOOL_VERSIONS[@]}"; do
  read -r name version <<<"$entry"
  cargo install --locked --root "$TOOLS" "$name" --version "$version"
done

echo
echo "Tools installed into $TOOLS/bin:"
ls "$TOOLS/bin"
echo "Python: $(python3 --version)"
