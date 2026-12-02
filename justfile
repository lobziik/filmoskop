# Filmoskop task runner. `just` with no arguments lists recipes.
# Serial port: the board is matched by USB VID/PID from espflash_ports.toml.
# Set ESPPORT (e.g. ESPPORT=/dev/cu.usbmodem5CF71226761) to force a port.

port := env("ESPPORT", "")
port_arg := if port == "" { "" } else { "--port " + port }
espflash := justfile_directory() / ".tools/bin/espflash"
elf := "firmware/target/riscv32imafc-esp-espidf/debug/filmoskop"

# List recipes
default:
    @just --list --unsorted

# Install pinned nightly, espflash and ldproxy into .tools/
bootstrap:
    scripts/bootstrap.sh

# Run host tests (core, dlpc2607)
test:
    cargo test

# Clippy on host crates and firmware, warnings are errors
lint:
    cargo clippy --all-targets -- -D warnings
    cd firmware && cargo clippy -- -D warnings

# Format all Rust code
fmt:
    cargo fmt --all
    cd firmware && cargo fmt

# Check formatting without changing files
fmt-check:
    cargo fmt --all --check
    cd firmware && cargo fmt --check

# Build firmware (first build: 10–20 min, fetches ESP-IDF)
build:
    cd firmware && cargo build

# Build, flash and open the serial monitor (Ctrl+C to exit)
flash:
    cd firmware && cargo run -- {{port_arg}}

# Open the serial monitor without flashing
monitor:
    {{espflash}} monitor --chip esp32p4 --elf {{elf}} {{port_arg}}

# Show chip type, revision, flash size
board-info:
    {{espflash}} board-info --chip esp32p4 {{port_arg}}

# Erase the whole flash
erase:
    {{espflash}} erase-flash --chip esp32p4 {{port_arg}}

# Test, lint and format check: run before handing work over
check: test lint fmt-check

# Remove firmware build output (keeps the downloaded ESP-IDF in .embuild)
clean:
    cd firmware && cargo clean
    cargo clean
