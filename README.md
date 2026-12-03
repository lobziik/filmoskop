# Filmoskop

> Content is there. Smell is not.

A filmstrip viewer for a 3-year-old child, similar to the Soviet "filmoskop". An NFC card selects the filmstrip. A knob
with viscous resistance scrolls it. A small DLP projector shows the image. Cartoons with sound play from an SD card. The
device operates offline.

## Hardware (prototype)

- **Controller:** Waveshare ESP32-P4-ETH. ESP32-P4 silicon v3.2, flash 32 MB, PSRAM 32 MB, microSD, ES8311 audio codec.
- **Projector:** TI DLPDLCR2000EVM (DLPC2607 + DLP2000, 640×360). Video: parallel RGB666. Control: I2C.
- **Input:** AS5600 magnetic angle sensor (knob), PN532 NFC reader, TSOP4838 IR receiver, microswitch in the card slot.

## Firmware

ESP-IDF v5.5 and Rust (`std`, `esp-idf-svc`). Target: `riscv32imafc-esp-espidf`, pinned nightly, `build-std`.

| Path                | Contents                                                                                            |
|---------------------|-----------------------------------------------------------------------------------------------------|
| `crates/film-core/` | Logic without hardware dependencies, `no_std`, host tests                                           |
| `crates/dlpc2607/`  | DLPC2607 I2C driver on `embedded-hal` 1.0, `no_std`, host tests                                     |
| `firmware/`         | ESP-IDF application, separate Cargo workspace                                                       |
| `scripts/`          | `bootstrap.sh`: pinned tools into `.tools/`. `flash.sh`: cargo runner. `check_lints.py`: lint guard |
| `docs/`             | Project documents (Russian), datasheets, reference code                                             |

## Quick start

Prerequisites: `rustup`, `pyenv`, `just`, `git`, `cmake`, `ninja`.

```sh
just bootstrap   # Install the pinned nightly, Python and tools into .tools/.
just check       # Run the host gate: lints, format, clippy, tests, typos.
just build       # Build the firmware. The first build takes 10–20 min.
just flash       # Build, flash and open the serial monitor.
just             # Show all recipes.
```

If espflash does not find the board, set `ESPPORT=/dev/cu.…`.

## Documents

- `docs/01-filmoskop-outline.md`: outline, architecture, stages.
- `docs/02-eth-proto-pinmap.md`: prototype wiring.
- `docs/03-dlp2000-startup.md`: DLPC2607 start and video input.
- `docs/notes/toolchain.md`: toolchain, pinned versions, reasons.
- `docs/notes/debugging.md`: debug plan (JTAG, GDB stub, core dump).
- `docs/README.md`: index of datasheets and reference material.

---

```
FUTURE GADGET #%^&?: FILMOSKOP
STATUS: POKIN AROUND
DIVERGENCE: ░░░░░░ (NOT THERE YET)

Burzhuin optics. Burzhuin silicon. Burzhuin AI.
Barrel of tokens and basket of compute.
Plokhish approves.
```
