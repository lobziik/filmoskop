#!/usr/bin/env bash
# Cargo runner: flash the ELF and open the serial monitor.
# Use the bootloader and partition table from the ESP-IDF build, not the espflash defaults.
# Only these agree with our sdkconfig: chip revision, flash size, partitions.
#
# Usage: flash.sh <elf> [espflash args]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ESPFLASH="$ROOT/.tools/bin/espflash"

[[ $# -ge 1 ]] || { echo "usage: $0 <elf> [espflash args...]" >&2; exit 2; }
ELF="$1"; shift
[[ -f "$ELF" ]] || { echo "error: ELF not found: $ELF" >&2; exit 1; }
[[ -x "$ESPFLASH" ]] || { echo "error: $ESPFLASH missing. Run scripts/bootstrap.sh" >&2; exit 1; }

# esp-idf-sys puts these files next to the ELF.
PROFILE_DIR="$(cd "$(dirname "$ELF")" && pwd)"
BOOTLOADER="$PROFILE_DIR/bootloader.bin"
PARTITIONS="$PROFILE_DIR/partition-table.bin"
for f in "$BOOTLOADER" "$PARTITIONS"; do
  [[ -f "$f" ]] || { echo "error: $f not found. Did the ESP-IDF build finish?" >&2; exit 1; }
done

exec "$ESPFLASH" flash --chip esp32p4 --monitor \
  --bootloader "$BOOTLOADER" --partition-table "$PARTITIONS" "$@" "$ELF"
