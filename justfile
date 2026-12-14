# espflash finds the board port from the USB VID/PID in espflash_ports.toml.
# To use a different port, set ESPPORT, for example ESPPORT=/dev/cu.usbmodem5CF71226761.

set shell := ["bash", "-euo", "pipefail", "-c"]

# Pinned tools from scripts/bootstrap.sh have priority over global tools.
export PATH := justfile_directory() / ".tools/bin" + ":" + env("PATH")

port := env("ESPPORT", "")
port_arg := if port == "" { "" } else { "--port " + port }
elf := "firmware/target/riscv32imafc-esp-espidf/debug/filmoskop"

# List recipes
default:
    @just --list --unsorted

# Install the pinned nightly and tools into .tools/
bootstrap:
    scripts/bootstrap.sh

# Host gate: lint guard, format, clippy, tests, typos. Run before you report work as done
check: guard
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo test --workspace --locked
    typos

# Firmware gate: format and clippy. Run when you change firmware/
check-fw: guard
    cd firmware && cargo fmt --check
    cd firmware && cargo clippy --locked -- -D warnings

# All gates, with the dependency audit
ci: check check-fw deny

# Audit licenses, advisories and sources of all dependencies
deny:
    cargo deny check
    cd firmware && cargo deny check

# Mutation tests: find code that the tests do not check
mutants:
    cargo mutants -p film-core -p dlpc2607

# Check the lint tables and the unsafe boundary
guard:
    python3 scripts/check_lints.py

# Run host tests
test:
    cargo test --workspace --locked

# Format the Rust code
fmt:
    cargo fmt --all
    cd firmware && cargo fmt

# Build the firmware. The first build downloads ESP-IDF (10–20 min)
build:
    cd firmware && cargo build --locked

# Build, flash and open the serial monitor. Ctrl+C stops it
flash:
    cd firmware && cargo run --locked -- {{port_arg}}

# Open the serial monitor. Does not flash
monitor:
    espflash monitor --chip esp32p4 --elf {{elf}} {{port_arg}}

# Show the chip type, revision and flash size
board-info:
    espflash board-info --chip esp32p4 {{port_arg}}

# Erase the whole flash
erase:
    espflash erase-flash --chip esp32p4 {{port_arg}}

# Convert a folder of pictures into SD card film frames (640x360 baseline JPEG)
frames src dst:
    scripts/prepare_frames.sh {{src}} {{dst}}

# Regenerate all four carrier variants (hardware/carrier/<N>layer-eth<rot>): board, routing, checks, fab files
carrier:
    just carrier-one 2 0
    just carrier-one 2 180
    just carrier-one 4 0
    just carrier-one 4 180

# Regenerate one carrier variant: copper layers (2|4), ETH rotation (0: USB-C right, 180: USB-C left)
carrier-one layers rot:
    python3 hardware/carrier/gen/generate.py --layers {{layers}} --eth-rot {{rot}}

# Refresh the JLC part data snapshot (hardware/carrier/jlc/parts.json). Needs network
carrier-parts:
    python3 -I hardware/carrier/gen/jlc.py refresh

# Remove the build output. Keeps ESP-IDF in firmware/.embuild
clean:
    cd firmware && cargo clean
    cargo clean
