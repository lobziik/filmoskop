//! Calls into ESP-IDF. This is the only module with unsafe code.

use esp_idf_svc::sys;

/// Size of the PSRAM that ESP-IDF found at boot, in bytes. Zero if there is no PSRAM.
pub(crate) fn psram_size() -> usize {
    // SAFETY: ESP-IDF initializes PSRAM before `main`. The function only reads state.
    unsafe { sys::esp_psram_get_size() }
}
