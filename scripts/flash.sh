#!/usr/bin/env bash
# Cargo runner for the firmware: flashes an ELF and opens the serial monitor.
#
# Flashes the bootloader and partition table that ESP-IDF built from our
# sdkconfig (chip revision, flash size, partitions), not espflash's bundled
# ones, so what runs on the board matches the build exactly.
#
# Usage: flash.sh <path/to/elf> [extra espflash args, e.g. --port /dev/cu.X]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ESPFLASH="$ROOT/.tools/bin/espflash"

[[ $# -ge 1 ]] || { echo "usage: $0 <elf> [espflash args...]" >&2; exit 2; }
ELF="$1"; shift
[[ -f "$ELF" ]] || { echo "error: ELF not found: $ELF" >&2; exit 1; }
[[ -x "$ESPFLASH" ]] || { echo "error: $ESPFLASH missing. Run scripts/bootstrap.sh" >&2; exit 1; }

# esp-idf-sys copies the IDF-built bootloader and partition table next to the ELF.
PROFILE_DIR="$(cd "$(dirname "$ELF")" && pwd)"
BOOTLOADER="$PROFILE_DIR/bootloader.bin"
PARTITIONS="$PROFILE_DIR/partition-table.bin"
for f in "$BOOTLOADER" "$PARTITIONS"; do
  [[ -f "$f" ]] || { echo "error: $f not found. Did the ESP-IDF build finish?" >&2; exit 1; }
done

exec "$ESPFLASH" flash --chip esp32p4 --monitor \
  --bootloader "$BOOTLOADER" --partition-table "$PARTITIONS" "$@" "$ELF"
