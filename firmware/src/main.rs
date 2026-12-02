//! Filmoskop firmware.

use esp_idf_svc::sys;

fn main() {
    // Must be the first call. It keeps the esp-idf-sys runtime patches in the binary.
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    // SAFETY: ESP-IDF initializes PSRAM before `main`. The function only reads state.
    let psram = unsafe { sys::esp_psram_get_size() };
    assert!(
        psram > 0,
        "PSRAM not available: check CONFIG_SPIRAM in sdkconfig.defaults"
    );
    log::info!("PSRAM {} MiB", psram / (1024 * 1024));
}
