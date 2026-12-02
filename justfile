# espflash finds the board port from the USB VID/PID in espflash_ports.toml.
# To use a different port, set ESPPORT, for example ESPPORT=/dev/cu.usbmodem5CF71226761.

port := env("ESPPORT", "")
port_arg := if port == "" { "" } else { "--port " + port }
espflash := justfile_directory() / ".tools/bin/espflash"
elf := "firmware/target/riscv32imafc-esp-espidf/debug/filmoskop"

# List recipes
default:
    @just --list --unsorted

# Install the pinned nightly, espflash and ldproxy into .tools/
bootstrap:
    scripts/bootstrap.sh

# Run host tests (core, dlpc2607)
test:
    cargo test

# Run clippy on host crates and firmware. Warnings are errors
lint:
    cargo clippy --all-targets -- -D warnings
    cd firmware && cargo clippy -- -D warnings

# Format the Rust code
fmt:
    cargo fmt --all
    cd firmware && cargo fmt

# Check the format. Does not change files
fmt-check:
    cargo fmt --all --check
    cd firmware && cargo fmt --check

# Build the firmware. The first build downloads ESP-IDF (10–20 min)
build:
    cd firmware && cargo build

# Build, flash and open the serial monitor. Ctrl+C stops it
flash:
    cd firmware && cargo run -- {{port_arg}}

# Open the serial monitor. Does not flash
monitor:
    {{espflash}} monitor --chip esp32p4 --elf {{elf}} {{port_arg}}

# Show the chip type, revision and flash size
board-info:
    {{espflash}} board-info --chip esp32p4 {{port_arg}}

# Erase the whole flash
erase:
    {{espflash}} erase-flash --chip esp32p4 {{port_arg}}

# Run tests, clippy and the format check. Do this before you give work for review
check: test lint fmt-check

# Remove the build output. Keeps ESP-IDF in firmware/.embuild
clean:
    cd firmware && cargo clean
    cargo clean
