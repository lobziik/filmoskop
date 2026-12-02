//! Filmoskop firmware entry point.
//!
//! For now: brings up ESP-IDF logging and checks PSRAM to confirm the
//! toolchain, flashing and memory config work on the board. The chip revision
//! is printed by the IDF bootloader on every boot.

use esp_idf_svc::sys;

fn main() {
    // Keeps esp-idf-sys runtime patches linked in; must be the first call.
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    // SAFETY: plain query; PSRAM is initialized by IDF before `main`.
    let psram = unsafe { sys::esp_psram_get_size() };
    assert!(
        psram > 0,
        "PSRAM not available: check CONFIG_SPIRAM in sdkconfig.defaults"
    );
    log::info!("PSRAM {} MiB", psram / (1024 * 1024));
}
