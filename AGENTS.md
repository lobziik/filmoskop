# AGENTS.md

Guidance for coding agents working in this repository. Project overview: `README.md`.

## Read first
- `docs/01-filmoskop-outline.md`: goals, architecture, milestones, open questions.
- `docs/02-eth-proto-pinmap.md`: which GPIO goes where. Never reassign pins without updating it.
- `docs/03-dlp2000-startup.md`: DLPC2607 protocol and power-up sequence.
- `docs/notes/toolchain.md`: pinned versions, build and flash flow.
- Datasheets live in `docs/datasheets/`, working third-party code in `docs/dlp2000-reference/`.

## Layout
- Root Cargo workspace (`core`, `dlpc2607`): `no_std`, built and tested on the host.
- `firmware/`: separate workspace, target `riscv32imafc-esp-espidf`, `build-std`. Do not add it to the root workspace.
- Put logic that does not need ESP-IDF into `core` or a dedicated `no_std` crate so it can be unit-tested on the host.

## Commands
Use `just` (see `justfile`; `just` lists recipes):
```sh
just bootstrap   # install pinned tools into .tools/
just check       # host tests + clippy (host and firmware) + fmt --check
just build       # firmware
just flash       # flash + monitor; needs the board, port via ESPPORT
```
Run `just check` before reporting work as done. When piping build output (e.g. `| tail`), use `set -o pipefail` so failures are not masked.

## Pinned versions (do not bump casually)
- Rust nightly in `rust-toolchain.toml`. Do not move past 2026-10-15: newer std fails to build for espidf (libc 0.2.191, `st_mtime` vs `st_mtim`). Details in `docs/notes/toolchain.md`.
- ESP-IDF via `ESP_IDF_VERSION` in `firmware/.cargo/config.toml`.
- Host tools in `scripts/bootstrap.sh`.
When changing any of them, update `docs/notes/toolchain.md` in the same change.

## Code rules
- Fail fast and loud: return errors or panic with a message that says what failed and how to fix it. No silent fallbacks, no swallowed errors, no defaulting required values.
- No `unsafe` outside FFI to ESP-IDF; every `unsafe` block gets a `// SAFETY:` comment.
- Document public types and functions with doc comments.
- Start every shell script with a short header after the shebang: why the script exists and how to use it.
- Comment only when the code cannot say it: why, constraints, hardware quirks, references to datasheets. Do not restate the code. No filler.
- Write code comments and doc comments in ASD-STE100 Simplified Technical English: approved words only, one topic per sentence, max 20 words per procedural sentence and 25 per descriptive sentence, active voice, imperative for instructions, no "-ing" verb forms as nouns or modifiers.
- Drivers are generic over `embedded-hal` 1.0 traits and get host tests with `embedded-hal-mock`.

## Docs and git
- Docs under `docs/` are written in Russian; code, comments and top-level files in English.
- Do not commit; the maintainer handles git.
