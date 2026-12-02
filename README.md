# Filmoskop

A portable take on the Soviet filmstrip viewer, built for a 3-year-old. An NFC card picks the filmstrip, a physical knob with viscous resistance scrolls it, and a pico DLP projector shows the image. Cartoons with sound play from an SD card. Everything works offline and responds instantly.

## Hardware (prototype)
- **Brains:** Waveshare ESP32-P4-ETH (ESP32-P4 rev v3.2, 32 MB flash, 32 MB PSRAM, microSD, ES8311 codec).
- **Projector:** TI DLPDLCR2000EVM (DLPC2607 + DLP2000, 640×360), fed parallel RGB666 + I2C control.
- **Input:** AS5600 magnetic angle sensor (knob), PN532 NFC reader, TSOP4838 IR receiver, card-slot microswitch.

## Firmware
ESP-IDF v5.5 + Rust (`std`, `esp-idf-svc`), target `riscv32imafc-esp-espidf`, pinned nightly with `build-std`.

| Path | Contents |
|---|---|
| `core/` | `no_std` hardware-independent logic (session, scrolling); host-tested |
| `dlpc2607/` | `no_std` DLPC2607 I2C driver over `embedded-hal` 1.0; host-tested |
| `firmware/` | ESP-IDF application, a separate Cargo workspace |
| `scripts/` | `bootstrap.sh` (pinned tools into `.tools/`), `flash.sh` (cargo runner) |
| `docs/` | Project docs (Russian), datasheets, reference code |

## Quick start
Prerequisites: `rustup`, `just`, `git`, `cmake`, `ninja`, pyenv with Python 3.13.3.

```sh
just bootstrap   # pinned nightly, espflash and ldproxy into .tools/
just test        # host tests for core and dlpc2607
just build       # first build takes 10–20 min: fetches ESP-IDF, builds std
just flash       # build, flash and open the serial monitor
just             # list all recipes
```
Set `ESPPORT=/dev/cu.…` if more than one serial port is present.

## Documentation
- `docs/01-filmoskop-outline.md`: project outline, architecture, milestones.
- `docs/02-eth-proto-pinmap.md`: prototype wiring.
- `docs/03-dlp2000-startup.md`: DLPC2607 bring-up and video input.
- `docs/notes/toolchain.md`: toolchain, pinned versions and why.
- `docs/README.md`: index of datasheets and reference material.
