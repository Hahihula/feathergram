//! What the camera and the bot share: modes, counters, the clock and the
//! photos on their way to the chat.

use core::{
    alloc::Layout,
    cell::Cell,
    sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering},
};

use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex},
    channel::Channel,
};
use embassy_time::Instant;
use esp_alloc::MemoryCapability;
use xiao_esp32s3_sense::camera::MAX_FRAME_BYTES;
use xiao_esp32s3_sense_app::{net::Clock, photos::Kind};

/// Low-power mode: photos per burst.
pub const BURST_PICTURES: u8 = 4;
/// Photos that can wait for the bot (in PSRAM, [`MAX_FRAME_BYTES`] each).
const PICTURES: usize = BURST_PICTURES as usize;

// Modes, set by the bot. Off after every start.
/// Seconds between time-lapse photos, 0 = off.
pub static TIMELAPSE_S: AtomicU32 = AtomicU32::new(0);
pub static MOTION_ON: AtomicBool = AtomicBool::new(false);
/// Low-power mode. It has its own motion photos: `MOTION_ON` and the
/// time-lapse are off meanwhile.
pub static LOW_POWER: AtomicBool = AtomicBool::new(false);
/// Sensitivity: changed area in ‰ (150 = 15 %).
pub static PERMILLE: AtomicU16 = AtomicU16::new(150);
/// A photo was asked for (`/photo`).
pub static PHOTO_REQUEST: AtomicBool = AtomicBool::new(false);

// For `/status`.
pub static FPS_X10: AtomicU32 = AtomicU32::new(0);
pub static MOTION_NOW: AtomicU16 = AtomicU16::new(0);
/// Photos sent, by [`Kind::index`].
pub static SENT: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
pub static FAILED: AtomicU32 = AtomicU32::new(0);
/// Photos not sent because all buffers were waiting to be sent.
pub static SKIPPED: AtomicU32 = AtomicU32::new(0);
/// Photos saved on the SD card.
pub static SAVED: AtomicU32 = AtomicU32::new(0);
/// The SD card could be used the last time.
pub static CARD_OK: AtomicBool = AtomicBool::new(false);

/// Wall clock, once NTP has answered.
static CLOCK: Mutex<CriticalSectionRawMutex, Cell<Option<Clock>>> = Mutex::new(Cell::new(None));

pub fn clock() -> Option<Clock> {
    CLOCK.lock(Cell::get)
}

pub fn set_clock(clock: Clock) {
    CLOCK.lock(|c| c.set(Some(clock)));
}

/// A photo on its way to the chat.
pub struct Picture {
    /// In PSRAM.
    data: &'static mut [u8],
    len: usize,
    pub kind: Kind,
    pub permille: u16,
    pub taken: Instant,
}

impl Picture {
    pub fn jpeg(&self) -> &[u8] {
        &self.data[..self.len]
    }

    /// Hands the buffer back to the camera.
    pub fn free(self) {
        // There are only as many buffers as the channel has room for.
        let _ = FREE.try_send(self.data);
    }
}

/// Empty buffers.
static FREE: Channel<CriticalSectionRawMutex, &'static mut [u8], PICTURES> = Channel::new();
/// Photos waiting for the bot to send them, oldest first.
pub static READY: Channel<CriticalSectionRawMutex, Picture, PICTURES> = Channel::new();

/// Allocates the photo buffers. Call once.
pub fn init_pictures() {
    for _ in 0..PICTURES {
        let _ = FREE.try_send(psram_buffer(MAX_FRAME_BYTES));
    }
}

/// Whether there is a buffer for another photo.
pub fn has_free_buffer() -> bool {
    !FREE.is_empty()
}

/// Queues `jpeg` for the bot. If all buffers are in use it is only counted.
pub fn post(kind: Kind, jpeg: &[u8], permille: u16) {
    let Ok(data) = FREE.try_receive() else {
        SKIPPED.fetch_add(1, Ordering::Relaxed);
        log::info!("{} photo not sent: too many are waiting", kind.name());
        return;
    };
    data[..jpeg.len()].copy_from_slice(jpeg);
    // There is room: `READY` holds as many photos as there are buffers.
    let _ = READY.try_send(Picture {
        data,
        len: jpeg.len(),
        kind,
        permille,
        taken: Instant::now(),
    });
}

/// A never-freed, zeroed buffer of `len` bytes in PSRAM.
pub fn psram_buffer(len: usize) -> &'static mut [u8] {
    let layout = Layout::from_size_align(len, 4).expect("valid layout");
    // SAFETY: the layout has a non-zero size.
    let ptr = unsafe { esp_alloc::HEAP.alloc_caps(MemoryCapability::External.into(), layout) };
    assert!(!ptr.is_null(), "out of PSRAM");
    // SAFETY: a fresh allocation of `len` bytes, zeroed before use and never
    // freed, so it can be borrowed for 'static.
    unsafe {
        ptr.write_bytes(0, len);
        core::slice::from_raw_parts_mut(ptr, len)
    }
}
