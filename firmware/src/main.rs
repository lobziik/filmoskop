//! Filmoskop firmware.

#[expect(
    unsafe_code,
    reason = "FFI to ESP-IDF. All unsafe code is in this module."
)]
mod ffi;

use esp_idf_svc::sys;

/// Failures during boot.
#[derive(Debug)]
enum BootError {
    /// ESP-IDF found no PSRAM. Check `CONFIG_SPIRAM` in `sdkconfig.defaults`.
    NoPsram,
}

fn main() -> Result<(), BootError> {
    // Must be the first call. It keeps the esp-idf-sys runtime patches in the binary.
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let psram = ffi::psram_size();
    if psram == 0 {
        return Err(BootError::NoPsram);
    }
    log::info!("PSRAM {} MiB", psram / (1024 * 1024));
    Ok(())
}
