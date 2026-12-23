//! Feathergram firmware for the Seeed XIAO ESP32-S3 Sense.
//!
//! 1. [`setup`]: Wi-Fi, bot token, owner chat and language come from flash,
//!    `SETUP.TXT` on the SD card or the USB console.
//! 2. [`bot`]: the Telegram bot. Every start begins with all modes off,
//!    online and waiting for commands.
//! 3. [`camera`]: watches a small picture for motion and takes the photos in
//!    Full HD. They go to the bot and to the SD card ([`storage`]).
//!
//! A new `SETUP.TXT` on the card restarts the firmware, which then applies it.

#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

extern crate alloc;

mod bot;
mod camera;
mod setup;
mod state;
mod storage;

use core::fmt::Debug;

use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use log::{error, info};
use xiao_esp32s3_sense::{board, camera_pins, sdcard::SdCard};
use xiao_esp32s3_sense_app::net;

use crate::{camera::FeederCamera, storage::Storage};

esp_bootloader_esp_idf::esp_app_desc!();

/// Internal heap on top of the RAM the bootloader used: Wi-Fi needs about
/// 60 KiB, Mbed TLS about 40 KiB per connection. It is a static array, so it
/// is missing from the main stack: don't make it larger than needed.
const EXTRA_HEAP: usize = 112 * 1024;

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    let mut p = board::init();
    board::init_logger();
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: board::RECLAIMED_HEAP);
    esp_alloc::heap_allocator!(size: EXTRA_HEAP);
    let timg0 = esp_hal::timer::timg::TimerGroup::new(p.TIMG0);
    esp_rtos::start(timg0.timer0, p.FROM_CPU_INTR0);
    board::wait_for_console().await;
    info!("Feathergram v{}", fg_core::VERSION);
    let psram = board::psram_heap(p.PSRAM);
    info!("PSRAM heap: {} KiB", psram / 1024);

    let card = match SdCard::new(p.SPI2, p.GPIO7, p.GPIO8, p.GPIO9, p.GPIO21) {
        Ok(card) => card,
        Err(e) => restart("SD card bus setup failed", e).await,
    };
    let setup = match setup::run(p.FLASH, p.USB_DEVICE, p.WIFI.reborrow(), card).await {
        Ok(setup) => setup,
        Err(e) => restart("setup failed", e).await,
    };

    let sccb = match board::i2c_camera(p.I2C1, p.GPIO40, p.GPIO39) {
        Ok(i2c) => i2c,
        Err(e) => restart("camera I2C init failed", e).await,
    };
    let pins = camera_pins!(p);
    let camera = match FeederCamera::new(p.LCD_CAM, p.DMA_CH0, pins, sccb).await {
        Ok(camera) => camera,
        Err(e) => restart("camera init failed (is its cable seated?)", e).await,
    };

    let wifi = net::station_config(&setup.wifi.ssid, &setup.wifi.password)
        .and_then(|config| net::start_switchable_wifi(&spawner, p.WIFI, config));
    let (stack, radio) = match wifi {
        Ok(wifi) => wifi,
        Err(e) => restart("Wi-Fi start failed", e).await,
    };
    let client =
        xiao_esp32s3_sense_app::https::HttpsClient::new(stack, p.RNG, p.ADC1, p.SHA, p.RSA, p.AES);
    let bot = bot::Bot::new(client, setup.settings, setup.store);
    spawner.spawn(bot::bot_task(stack, radio, bot).expect("spawn bot task"));

    let storage = Storage::new(setup.card, setup.handled);
    camera.run(storage).await
}

/// Logs what failed and restarts after a while.
async fn restart(what: &str, e: impl Debug) -> ! {
    error!("{what}: {e:?}; restarting in 10 s");
    Timer::after(Duration::from_secs(10)).await;
    esp_hal::system::software_reset()
}
