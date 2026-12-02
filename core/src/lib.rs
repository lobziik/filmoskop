//! Hardware-independent filmoskop logic.
//!
//! Everything here is `no_std` and free of ESP-IDF types, so it is unit-tested
//! on the host (`cargo test` from the repo root) and reused by `firmware`.
//! Planned contents: session state machine (card in/out), mapping knob angle
//! to film-strip offset, film manifest parsing.
#![no_std]
