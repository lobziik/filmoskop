#!/usr/bin/env bash
# Install the pinned host tools into .tools/. The build then does not use the global tool versions.
# Python comes from pyenv (version in .python-version). pyenv shims also work for cargo and the IDE outside just.
# You can run it again: cargo and pyenv skip installed versions.
# ESP-IDF is not installed here. The first firmware build downloads it.
# Freerouting (autorouter for hardware/carrier, `just carrier`) is a jar; it needs Java 21 or newer.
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

# Freerouting 2.1.0 is the newest release that runs on Java 21-24 (2.2+ need Java 25).
# GitHub publishes no digest for this asset: the hash below is the file checked on 2026-12-09.
FREEROUTING_VERSION="2.1.0"
FREEROUTING_SHA256="2c07d58f75dac03782664081e7a58b41c25400d871a9fcf166a2ea6fe60d5def"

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

FR_JAR="$TOOLS/freerouting/freerouting-$FREEROUTING_VERSION.jar"
if [[ ! -f "$FR_JAR" ]]; then
  mkdir -p "$TOOLS/freerouting"
  curl -fsSL -o "$FR_JAR.part" \
    "https://github.com/freerouting/freerouting/releases/download/v$FREEROUTING_VERSION/freerouting-$FREEROUTING_VERSION.jar"
  mv "$FR_JAR.part" "$FR_JAR"
fi
echo "$FREEROUTING_SHA256  $FR_JAR" | shasum -a 256 -c - || {
  echo "error: $FR_JAR has a wrong SHA-256. Delete it and run again." >&2
  exit 1
}

echo
echo "Tools installed into $TOOLS/bin:"
ls "$TOOLS/bin"
echo "Python: $(python3 --version)"
