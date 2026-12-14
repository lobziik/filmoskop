#!/usr/bin/env bash
# Install the pinned host tools into .tools/. The build then does not use the global tool versions.
# Python comes from pyenv (version in .python-version). pyenv shims also work for cargo and the IDE outside just.
# You can run it again: cargo and pyenv skip installed versions.
# ESP-IDF is not installed here. The first firmware build downloads it.
# Freerouting (autorouter for hardware/carrier, `just carrier`) is a jar; it needs Java 25 or newer.
# The script links that Java as .tools/bin/freerouting-java (macOS java_home, else Homebrew openjdk).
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

# Freerouting 2.6.0 (release 2026-11-25) needs Java 25 or newer.
# The hash is the asset digest that GitHub publishes for the release.
FREEROUTING_VERSION="2.6.0"
FREEROUTING_SHA256="a2929fe37767a71d119f52ac99a1615a9aa2b0538742fa514ddafd72a7785729"
FREEROUTING_JAVA_MIN=25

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

# Java for Freerouting. The system java can be older; take a registered JDK first, then the
# Homebrew openjdk (keg-only, so it is not in PATH).
java_major() { "$1" -version 2>&1 | sed -nE '1s/.*version "([0-9]+).*/\1/p'; }
FR_JAVA=""
for candidate in \
  "$(/usr/libexec/java_home -v "$FREEROUTING_JAVA_MIN+" 2>/dev/null)/bin/java" \
  /opt/homebrew/opt/openjdk/bin/java \
  /usr/local/opt/openjdk/bin/java; do
  if [[ -x "$candidate" ]] && (( $(java_major "$candidate") >= FREEROUTING_JAVA_MIN )); then
    FR_JAVA="$candidate"
    break
  fi
done
if [[ -z "$FR_JAVA" ]]; then
  echo "error: no Java $FREEROUTING_JAVA_MIN+ found for Freerouting. Install one (brew install openjdk) and run again." >&2
  exit 1
fi
ln -sfn "$FR_JAVA" "$TOOLS/bin/freerouting-java"
echo "Freerouting Java: $FR_JAVA ($("$FR_JAVA" -version 2>&1 | head -1))"

echo
echo "Tools installed into $TOOLS/bin:"
ls "$TOOLS/bin"
echo "Python: $(python3 --version)"
