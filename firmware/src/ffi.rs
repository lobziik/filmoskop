//! Calls into ESP-IDF. This is the only module with unsafe code.

use core::ffi::c_char;

use esp_idf_svc::sys;

/// Application descriptor. The bootloader and the `app_init` log read it.
///
/// ESP-IDF defines a weak descriptor with the name of the `esp-idf-sys` build project, `libespidf`.
/// This strong symbol replaces it. The fields follow `components/esp_app_format/esp_app_desc.c` of
/// ESP-IDF v5.5. The compile time and date are UTC, from `build.rs`.
/// The flash tool writes the ELF SHA-256 into the image.
// SAFETY: ESP-IDF expects this C symbol name in this section. No other item exports this name.
#[unsafe(export_name = "esp_app_desc")]
#[unsafe(link_section = ".rodata_desc")]
#[used]
static APP_DESC: sys::esp_app_desc_t = sys::esp_app_desc_t {
    magic_word: sys::ESP_APP_DESC_MAGIC_WORD,
    secure_version: 0,
    reserv1: [0; 2],
    version: c_string(env!("FILMOSKOP_GIT_VERSION")),
    project_name: c_string(env!("CARGO_PKG_NAME")),
    time: c_string(env!("FILMOSKOP_BUILD_TIME")),
    date: c_string(env!("FILMOSKOP_BUILD_DATE")),
    idf_ver: c_string(env!("ESP_IDF_VERSION")),
    app_elf_sha256: [0; 32],
    min_efuse_blk_rev_full: u32_to_u16(sys::CONFIG_ESP_EFUSE_BLOCK_REV_MIN_FULL),
    max_efuse_blk_rev_full: u32_to_u16(sys::CONFIG_ESP_EFUSE_BLOCK_REV_MAX_FULL),
    mmu_page_size: log2(sys::CONFIG_MMU_PAGE_SIZE),
    reserv3: [0; 3],
    reserv2: [0; 18],
};

/// Converts `s` to a NUL-terminated C string array. Compilation fails if `s` does not fit.
const fn c_string<const N: usize>(s: &str) -> [c_char; N] {
    let bytes = s.as_bytes();
    assert!(
        bytes.len() < N,
        "string does not fit in the app descriptor field"
    );
    let mut out = [0; N];
    let mut i = 0;
    while i < bytes.len() {
        out[i] = c_char::from_ne_bytes([bytes[i]]);
        i += 1;
    }
    out
}

/// Converts `v` to `u16`. Compilation fails if `v` does not fit.
const fn u32_to_u16(v: u32) -> u16 {
    assert!(v <= 0xFFFF, "value does not fit in u16");
    let [b0, b1, _, _] = v.to_le_bytes();
    u16::from_le_bytes([b0, b1])
}

/// Base-2 logarithm of `v`. Compilation fails if `v` is not a power of two.
const fn log2(v: u32) -> u8 {
    assert!(v.is_power_of_two(), "MMU page size is not a power of two");
    let mut rest = v;
    let mut n = 0;
    while rest > 1 {
        rest >>= 1;
        n += 1;
    }
    n
}

/// Size of the PSRAM that ESP-IDF found at boot, in bytes. Zero if there is no PSRAM.
pub(crate) fn psram_size() -> usize {
    // SAFETY: ESP-IDF initializes PSRAM before `main`. The function only reads state.
    unsafe { sys::esp_psram_get_size() }
}
