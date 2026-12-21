//! Feathergram firmware for the Seeed XIAO ESP32-S3 Sense.
//!
//! Skeleton: boots the board, logs the version and stays alive. The app
//! (provisioning, Wi-Fi, camera, Telegram) is built on top of this.

#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use embassy_executor::Spawner;
use embassy_time::{Duration, Instant, Timer};
use esp_backtrace as _;
use log::info;
use xiao_esp32s3_sense::board;

esp_bootloader_esp_idf::esp_app_desc!();

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[esp_rtos::main]
async fn main(_spawner: Spawner) -> ! {
    let peripherals = board::init();
    board::init_logger();
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: board::RECLAIMED_HEAP);
    let timg0 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);
    board::wait_for_console().await;

    info!("Feathergram v{}", fg_core::VERSION);

    loop {
        Timer::after(Duration::from_secs(60)).await;
        info!("alive, uptime {} s", Instant::now().as_secs());
    }
}
