# AGENTS.md

Rules for coding agents in this repository. Project overview: `README.md`.

## Read first

- `docs/01-filmoskop-outline.md`: goals, architecture, milestones, open questions.
- `docs/02-eth-proto-pinmap.md`: which GPIO goes where. Never reassign pins without updating it.
- `docs/03-dlp2000-startup.md`: DLPC2607 protocol and start sequence.
- `docs/notes/toolchain.md`: pinned versions, build and flash flow.
- `docs/notes/debugging.md`: debug options and plan.
- Datasheets: `docs/datasheets/`. Working third-party code: `docs/dlp2000-reference/`.

## Layout and boundaries

| Path                           | What                                              | Constraints                                                       |
|--------------------------------|---------------------------------------------------|-------------------------------------------------------------------|
| `crates/film-core`             | session, scrolling, knob mapping, film manifest   | `no_std`, no `alloc`, no I/O, no clock: time comes as a parameter |
| `crates/dlpc2607`              | DLPC2607 driver over `embedded_hal::i2c::I2c` 1.0 | `no_std`, no `alloc`, delays only via a `DelayNs` parameter       |
| `firmware/`                    | glue: init, tasks, ISRs, FFI to ESP-IDF           | separate workspace, target `riscv32imafc-esp-espidf`              |
| `firmware/src/ffi.rs` (`ffi/`) | the **only** place with `unsafe`                  | `// SAFETY:` on every block                                       |
| `firmware/components/video`    | C: RGB panel, JPEG, PPA (planned)                 | `-Wall -Wextra -Werror`                                           |

- If logic can be tested on the host, it lives in `crates/`, not in `firmware`.
- `firmware` only translates hardware events into core events, and core effects into hardware calls.
- Never add `firmware` to the root workspace.

## Done = green gate

- `just check` (host: lint guard, fmt, clippy `-D warnings`, tests, typos) before you report work as done.
- Changed `firmware/`: also `just check-fw`.
- You cannot see the hardware. Report separately: **compiles / tests green** and **needs a hardware check: <what and how to see it>**. Never write "works" without a run on the device.
- When you pipe build output (`| tail`), use `set -o pipefail` so failures stay visible.

## Hardware source of truth

- Registers, timings, pins, start order come only from `docs/` or a datasheet. Every constant gets a reference comment: `// DLPS030 §7.3` or `// docs/03-dlp2000-startup.md §6.5`.
- `[код]` marks in docs = taken from third-party code, not from TI documents. Do not raise their status.
- If the sources do not say it, **do not invent it**. Write `// TODO(hw): <question>` and put the question in your report.

## Needs maintainer approval

- Edits to `clippy.toml`, `rustfmt.toml`, `deny.toml`, `_typos.toml`, `rust-toolchain.toml`, the `[workspace.lints]` tables, `scripts/`, `sdkconfig.defaults`, this file.
- Adding or updating dependencies (`cargo add`, `cargo update`, edits to `[dependencies]`).
- `just flash` and anything else that writes to the board.
- If a lint blocks you, stop and explain. Do not work around it.

## Forbidden

- `#[allow(...)]`. Use `#[expect(lint, reason = "...")]` on the item, not on the module. The reason is specific, not "false positive".
- `unwrap`/`expect`/`panic!`/`todo!`/`unreachable!` outside tests. Errors are specific `enum`s. No `anyhow` or `Box<dyn Error>` in libraries.
- Silent fallbacks: `unwrap_or(default)`, `.ok()`, `let _ =` on a `Result` that hides a failure.
- `as`. Use `From`/`TryFrom`/explicit `wrapping_*`/`saturating_*`/`checked_*`. In `crates/` all arithmetic is explicit (`arithmetic_side_effects`).
- `static mut`, `transmute`, `std::thread::sleep`.
- In the hot path (frame loop, RMT/GPIO ISR callbacks, VSYNC): allocation, logging, locks, I2C.
- Editing a snapshot/golden test so that it passes. Only when the spec changed, and say so.
- Drive-by refactors. One logical step per diff.

## How to write

- **Types instead of comments.** Newtypes for units: `Angle12`, `FilmPx`, `LedCurrent` (11 bits, the constructor validates). DLPC registers are an `enum` with `#[repr(u8)]`; no bare numbers in driver code.
- **Typestate for the DLPC:** `Booting → Frozen → Configured → Running`. A call in the wrong state must not compile. Order: `docs/03-dlp2000-startup.md` §6.
- **The core is a pure function:** `fn step(state, Event) -> (State, Effects)`. Events: `CardInserted(Uid)`, `CardRemoved`, `Crank(Angle12)`, `Ir(Cmd)`, `Tick(Instant)`. Effects are data; `firmware` executes them.
- **One task owns the I2C bus.** AS5600 reads have priority; long PN532 transactions must not delay the knob. Share the bus through this task, not through `embedded-hal-bus` from several threads.
- `match` on our own enums without `_ =>`.

## Comments

- Comment only when the code cannot say it: why, constraints, hardware quirks, datasheet references. Do not restate the code. No filler.
- Write comments and doc comments in ASD-STE100 Simplified Technical English: approved words only, one topic per sentence, max 20 words per procedural sentence and 25 per descriptive sentence, active voice, imperative for instructions, no "-ing" verb forms as nouns or modifiers.
- Document public types and functions.
- Start every shell script with a short header after the shebang: why the script exists and how to use it.

## Tests

- Every logic change gets a test in the same diff.
- `film-core`: property tests for scrolling: wrap 4095→0 in both directions, monotonic, no jump larger than one knob step, offset stays inside the strip.
- `dlpc2607`: `embedded-hal-mock` with the exact I2C transaction sequence. The start sequence is a snapshot test, checked against §6 of `docs/03-dlp2000-startup.md`.

## Commands

```sh
just check       # host gate
just check-fw    # firmware build + clippy
just ci          # all gates + cargo-deny
just mutants     # do the tests catch anything?
just flash       # only after the maintainer confirms
just             # all recipes
```

## Pinned versions

- Rust nightly in `rust-toolchain.toml`. Do not move past 2026-10-15: newer std does not build for espidf (libc 0.2.191, `st_mtime` vs `st_mtim`).
- ESP-IDF: `ESP_IDF_VERSION` in `firmware/.cargo/config.toml`.
- Host tools: `scripts/bootstrap.sh`. Python: `.python-version`, through pyenv.
- Run builds through `just`: it puts `.tools/bin` first in `PATH`.
- When you change a version, update `docs/notes/toolchain.md` in the same change.

## Language and git

- Identifiers, code comments and top-level files: English. Documents in `docs/`: Russian.
- Do not commit unless the maintainer asks.
