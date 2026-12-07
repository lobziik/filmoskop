//! Aligned buffers for DMA. Part of the unsafe FFI module.

use core::ffi::c_void;

use esp_idf_svc::sys;

/// Buffer alignment, bytes. It is a multiple of every cache line on the P4 (L1 64 B, L2 64 or
/// 128 B). The SD driver reads straight into a buffer by DMA only when the start and the length
/// are aligned to the cache line; else it reads through a small temporary buffer, which it
/// allocates for each call (`sdmmc_read_sectors`, ESP-IDF v5.5).
pub(crate) const DMA_ALIGN: usize = 128;

/// A zeroed buffer in PSRAM, of [`DMA_ALIGN`]-aligned start and length, for DMA. Freed on drop.
/// PSRAM is enough: the SD card reads into it as fast as into internal RAM (11 MB/s, measured
/// 2026-12-08).
pub(crate) struct DmaBuf {
    ptr: *mut u8,
    len: usize,
}

// SAFETY: the buffer is plain memory with no thread affinity. All access goes through `&self` or
// `&mut self`.
unsafe impl Send for DmaBuf {}

impl core::fmt::Debug for DmaBuf {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DmaBuf")
            .field("len", &self.len)
            .finish_non_exhaustive()
    }
}

impl DmaBuf {
    /// Allocates `len` bytes, rounded up to [`DMA_ALIGN`]. `None` if there is no memory.
    pub(crate) fn new(len: usize) -> Option<Self> {
        let len = len.checked_next_multiple_of(DMA_ALIGN)?;
        let caps = sys::MALLOC_CAP_SPIRAM | sys::MALLOC_CAP_8BIT;
        // SAFETY: plain allocation; the result is checked for null.
        let ptr = unsafe { sys::heap_caps_aligned_alloc(DMA_ALIGN, len, caps) }.cast::<u8>();
        if ptr.is_null() {
            return None;
        }
        // SAFETY: `ptr` is valid for `len` bytes and not yet shared.
        unsafe { ptr.write_bytes(0, len) };
        Some(Self { ptr, len })
    }
}

impl core::ops::Deref for DmaBuf {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        // SAFETY: `ptr` is valid for `len` bytes for the life of `self`.
        unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl core::ops::DerefMut for DmaBuf {
    fn deref_mut(&mut self) -> &mut [u8] {
        // SAFETY: `ptr` is valid for `len` bytes for the life of `self`; `&mut self` is unique.
        unsafe { core::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

impl Drop for DmaBuf {
    fn drop(&mut self) {
        // SAFETY: `ptr` came from `heap_caps_aligned_alloc` and is freed once, here.
        unsafe { sys::heap_caps_free(self.ptr.cast::<c_void>()) };
    }
}
