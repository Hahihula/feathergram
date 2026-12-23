//! The camera: watches a small picture for motion and takes the photos in
//! Full HD.
//!
//! The sensor sends one size at a time. It is switched to Full HD for the
//! photos and back afterwards, and each time the first frames are dropped
//! until the exposure has settled.

use core::sync::atomic::Ordering;

use embassy_time::{Duration, Instant, Timer};
use esp_hal::{
    Blocking,
    i2c::master::I2c,
    peripherals::{DMA_CH0, LCD_CAM},
};
use fg_core::burst::Cooldown;
use log::{info, warn};
use static_cell::ConstStaticCell;
use xiao_esp32s3_sense::{
    camera::{Camera, CameraPins, Error, FrameSize, MAX_FRAME_BYTES},
    jpeg::dimensions,
    jpeg_dc::{LumaMapper, MapSize},
    motion::{Config as MotionConfig, MotionDetector},
};
use xiao_esp32s3_sense_app::photos::Kind;

use crate::{
    state::{
        BURST_PICTURES, FPS_X10, LOW_POWER, MOTION_NOW, MOTION_ON, PERMILLE, PHOTO_REQUEST,
        TIMELAPSE_S, has_free_buffer, init_pictures, post, psram_buffer,
    },
    storage::Storage,
};

/// For the motion detector.
const DETECT_SIZE: FrameSize = FrameSize::Vga;
/// Sensor lines per frame while watching for motion: 10 frames/s instead of
/// 27.7 (at 783 lines), to save power.
const DETECT_LINES: u16 = 2169;
/// The sensor pauses for about 64 ms after each of these frames. Decoding
/// takes about 13 ms of it; sleep for most of the rest.
const DETECT_PAUSE: Duration = Duration::from_millis(40);
/// Detector settings that count frames, for 10 frames/s: 8 s to learn the
/// background, motion in 2 frames in a row, and a change that stays fades
/// into the background as fast as with the defaults at 27.7 frames/s.
const WARM_UP_FRAMES: u16 = 80;
const MOTION_FRAMES: u8 = 2;
const FADE_FRAMES: u8 = 24;
const PHOTO_SIZE: FrameSize = FrameSize::Fhd;
const QUALITY: u8 = 12;
/// Room for the brightness map of a Full HD frame, one byte per 8 x 8 block.
const MAP_BYTES: usize = 240 * 135;
/// The rows of the detection map that are also in the photos: Full HD is
/// 16:9 and cuts off the top and bottom of the 4:3 picture. Motion there
/// would only give photos without a bird.
const VISIBLE_ROWS: core::ops::Range<usize> = 10..52;

/// Frames dropped after a change of size, for the exposure to settle.
const PHOTO_SETTLE_FRAMES: u32 = 6;
const DETECT_SETTLE_FRAMES: u32 = 3;
/// Frames to wait for the new size, and tries for an undamaged photo.
const SWITCH_FRAMES: u32 = 20;
const PHOTO_TRIES: u32 = 4;

/// `/motion`: at most one photo this often.
pub const MOTION_GAP: Duration = Duration::from_secs(10);
/// Low-power mode: from the start of a burst to the next, so that constant
/// motion doesn't keep the radio on, and between the photos of a burst.
const BURST_EVERY: Duration = Duration::from_secs(30);
const BURST_GAP: Duration = Duration::from_secs(1);
/// How often to look for a new `SETUP.TXT` on the card.
const SETUP_EVERY: Duration = Duration::from_secs(5);
/// Statistics interval on the console.
const STATS_EVERY: Duration = Duration::from_secs(10);

/// Photos to take now.
struct Shoot {
    kind: Kind,
    count: u8,
    permille: u16,
}

pub struct FeederCamera {
    camera: Camera<'static>,
    mapper: &'static mut LumaMapper,
    map: &'static mut [u8],
    /// The latest photo.
    photo: &'static mut [u8],
}

impl FeederCamera {
    /// Starts the camera for motion detection. Call once.
    #[allow(
        clippy::large_stack_frames,
        reason = "called once from main, at start-up"
    )]
    pub async fn new(
        lcd_cam: LCD_CAM<'static>,
        dma: DMA_CH0<'static>,
        pins: CameraPins<'static>,
        sccb: I2c<'static, Blocking>,
    ) -> Result<Self, Error> {
        // The decoder tables (11 KiB) live in a static, not on the stack.
        static MAPPER: ConstStaticCell<LumaMapper> = ConstStaticCell::new(LumaMapper::new());
        let mut camera = Camera::new(lcd_cam, dma, pins, sccb, DETECT_SIZE, QUALITY).await?;
        camera.sensor().set_total_lines(DETECT_LINES)?;
        init_pictures();
        Ok(Self {
            camera,
            mapper: MAPPER.take(),
            map: psram_buffer(MAP_BYTES),
            photo: psram_buffer(MAX_FRAME_BYTES),
        })
    }

    /// Detects motion and takes photos, forever.
    #[allow(
        clippy::large_stack_frames,
        reason = "called once from main; the future is part of main's"
    )]
    pub async fn run(mut self, mut storage: Storage) -> ! {
        let mut detector = MotionDetector::new(MotionConfig {
            warm_up: WARM_UP_FRAMES,
            min_frames: MOTION_FRAMES,
            fade: FADE_FRAMES,
            ..MotionConfig::default()
        });
        let mut timelapse_s = 0;
        let mut next_timelapse = Instant::now();
        let mut motion_gap = Cooldown::new(MOTION_GAP.as_millis());
        let mut burst_gap = Cooldown::new(BURST_EVERY.as_millis());
        let mut next_setup_check = Instant::now();
        let mut stats_since = Instant::now();
        let mut frames = 0u32;
        let mut max_permille = 0u16;
        loop {
            if Instant::now() >= next_setup_check {
                if storage.has_new_setup() {
                    info!("new SETUP.TXT on the SD card: restarting to apply it");
                    Timer::after(Duration::from_millis(100)).await;
                    esp_hal::system::software_reset();
                }
                next_setup_check = Instant::now() + SETUP_EVERY;
            }

            let frame = match self.camera.capture_frame().await {
                Ok(frame) => frame.jpeg,
                Err(e) => {
                    warn!("capture failed: {e:?}");
                    Timer::after(Duration::from_millis(100)).await;
                    continue;
                }
            };
            frames += 1;

            let config = MotionConfig {
                min_changed_permille: PERMILLE.load(Ordering::Relaxed),
                ..detector.config()
            };
            if config != detector.config() {
                detector.set_config(config);
            }
            // The detector keeps learning the background while motion is
            // off, so the modes work at once.
            let motion = match self.mapper.luma_map(frame, self.map) {
                Ok(size) if size.height >= VISIBLE_ROWS.end => {
                    let visible = MapSize {
                        height: VISIBLE_ROWS.len(),
                        ..size
                    };
                    detector.update(&self.map[VISIBLE_ROWS.start * size.width..], visible)
                }
                Ok(_) => continue,
                Err(e) => {
                    warn!("frame not decodable: {e:?} ({} bytes)", frame.len());
                    continue;
                }
            };
            max_permille = max_permille.max(motion.permille);
            MOTION_NOW.store(motion.permille, Ordering::Relaxed);

            let interval = TIMELAPSE_S.load(Ordering::Relaxed);
            if interval != timelapse_s {
                // A new interval starts with a photo right away.
                timelapse_s = interval;
                next_timelapse = Instant::now();
            }
            let now = Instant::now();
            let one = |kind| Shoot {
                kind,
                count: 1,
                permille: motion.permille,
            };
            // A photo that was asked for waits until it can be sent.
            let shoot = if has_free_buffer() && PHOTO_REQUEST.swap(false, Ordering::Relaxed) {
                Some(one(Kind::Photo))
            } else if motion.detected
                && LOW_POWER.load(Ordering::Relaxed)
                && burst_gap.trigger(now.as_millis())
            {
                Some(Shoot {
                    count: BURST_PICTURES,
                    ..one(Kind::Motion)
                })
            } else if motion.detected
                && MOTION_ON.load(Ordering::Relaxed)
                && motion_gap.trigger(now.as_millis())
            {
                Some(one(Kind::Motion))
            } else if timelapse_s > 0 && now >= next_timelapse {
                next_timelapse = now + Duration::from_secs(u64::from(timelapse_s));
                Some(one(Kind::Timelapse))
            } else {
                None
            };
            if let Some(shoot) = shoot {
                if let Err(e) = self.shoot(&shoot, &mut storage).await {
                    warn!("photo failed: {e:?}");
                }
                if let Err(e) = self.watch().await {
                    warn!("switching back to motion detection failed: {e:?}");
                }
                // The pause would only confuse the statistics.
                stats_since = Instant::now();
                frames = 0;
            } else {
                Timer::after(DETECT_PAUSE).await;
            }

            let elapsed = stats_since.elapsed();
            if elapsed >= STATS_EVERY {
                let fps_x10 = (u64::from(frames) * 10_000 / elapsed.as_millis().max(1)) as u32;
                FPS_X10.store(fps_x10, Ordering::Relaxed);
                info!(
                    "{}.{} frames/s | motion up to {}.{} % | stream restarts {}",
                    fps_x10 / 10,
                    fps_x10 % 10,
                    max_permille / 10,
                    max_permille % 10,
                    self.camera.restarts()
                );
                stats_since = Instant::now();
                frames = 0;
                max_permille = 0;
            }
        }
    }

    /// Takes `shoot.count` photos, [`BURST_GAP`] apart, and hands them to the
    /// bot and the card. Leaves the camera at [`PHOTO_SIZE`].
    async fn shoot(&mut self, shoot: &Shoot, storage: &mut Storage) -> Result<(), Error> {
        let started = Instant::now();
        self.switch_to(PHOTO_SIZE, PHOTO_SETTLE_FRAMES).await?;
        for n in 0..shoot.count {
            let taken = Instant::now();
            let len = self.photo().await?;
            let jpeg = &self.photo[..len];
            info!(
                "{} photo {}/{}: {} KiB, {} ms after the trigger",
                shoot.kind.name(),
                n + 1,
                shoot.count,
                jpeg.len() / 1024,
                started.elapsed().as_millis()
            );
            post(shoot.kind, jpeg, shoot.permille);
            storage.save(shoot.kind, jpeg);
            if n + 1 < shoot.count {
                Timer::at(taken + BURST_GAP).await;
            }
        }
        Ok(())
    }

    /// Copies the next undamaged frame of [`PHOTO_SIZE`] to `self.photo` and
    /// returns its length.
    async fn photo(&mut self) -> Result<usize, Error> {
        for _ in 0..PHOTO_TRIES {
            let jpeg = self.camera.capture().await?;
            // Damaged frames don't decode.
            if dimensions(jpeg) == Some(PHOTO_SIZE.size())
                && self.mapper.luma_map(jpeg, self.map).is_ok()
            {
                self.photo[..jpeg.len()].copy_from_slice(jpeg);
                return Ok(jpeg.len());
            }
        }
        Err(Error::Timeout)
    }

    /// Goes back to watching for motion.
    async fn watch(&mut self) -> Result<(), Error> {
        self.switch_to(DETECT_SIZE, DETECT_SETTLE_FRAMES).await
    }

    /// Changes the frame size and waits until such frames arrive and the
    /// exposure has settled.
    async fn switch_to(&mut self, size: FrameSize, settle: u32) -> Result<(), Error> {
        self.camera.configure(size, QUALITY)?;
        if size == DETECT_SIZE {
            self.camera.sensor().set_total_lines(DETECT_LINES)?;
        }
        for _ in 0..SWITCH_FRAMES {
            if dimensions(self.camera.capture().await?) == Some(size.size()) {
                for _ in 0..settle {
                    self.camera.capture().await?;
                }
                return Ok(());
            }
        }
        Err(Error::Timeout)
    }
}
