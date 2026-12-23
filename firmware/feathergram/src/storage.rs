//! The SD card while the feeder runs: photos in `CAM/`, and a look for a new
//! `SETUP.TXT`.
//!
//! The card is opened for every access and nothing stays open in between, so
//! it can be pulled out and swapped at any time except during a write.

use core::{ops::ControlFlow, sync::atomic::Ordering};

use esp_hal_provisioning::file::{
    Fingerprint,
    sd::{self, SdError},
};
use log::{info, warn};
use xiao_esp32s3_sense::sdcard::{
    MAX_CLOCK, SdCard,
    embedded_sdmmc::{
        Directory, Error as FsError, Mode, SdCardError, TimeSource, Timestamp, VolumeIdx,
        VolumeManager,
    },
};
use xiao_esp32s3_sense_app::photos::{Counters, Kind, PhotoName};

use crate::{
    setup::SETUP_FILE,
    state::{CARD_OK, SAVED, clock},
};

/// The photo directory.
const DIR: &str = "CAM";

type Root<'a> = Directory<'a, SdCard<'static>, NetTime, 4, 4, 1>;
type Result<T> = core::result::Result<T, SdError<SdCardError>>;

/// File dates from NTP (UTC); a fixed date until it has answered.
struct NetTime;

impl TimeSource for NetTime {
    fn get_timestamp(&self) -> Timestamp {
        clock().map_or(
            Timestamp {
                year_since_1970: 56,
                zero_indexed_month: 0,
                zero_indexed_day: 0,
                hours: 0,
                minutes: 0,
                seconds: 0,
            },
            |clock| {
                let t = clock.now();
                Timestamp {
                    year_since_1970: (t.year - 1970).clamp(0, 255) as u8,
                    zero_indexed_month: t.month - 1,
                    zero_indexed_day: t.day - 1,
                    hours: t.hour,
                    minutes: t.minute,
                    seconds: t.second,
                }
            },
        )
    }
}

/// The SD card.
pub struct Storage {
    /// `None` only during an access.
    card: Option<SdCard<'static>>,
    /// The numbers used on this card, once they were looked up.
    counters: Option<Counters>,
    /// The `SETUP.TXT` the setup has already seen.
    handled: Option<Fingerprint>,
}

impl Storage {
    pub fn new(card: SdCard<'static>, handled: Option<Fingerprint>) -> Self {
        Self {
            card: Some(card),
            counters: None,
            handled,
        }
    }

    /// Runs `f` on the root directory.
    #[allow(
        clippy::large_stack_frames,
        reason = "called from the camera loop on the main stack, which has room"
    )]
    fn with_root<R>(&mut self, f: impl FnOnce(&Root<'_>) -> Result<R>) -> Result<R> {
        let card = self
            .card
            .take()
            .expect("the card is back after each access");
        let manager: VolumeManager<_, _, 4, 4, 1> = VolumeManager::new(card, NetTime);
        let result = manager
            .open_volume(VolumeIdx(0))
            .map_err(SdError::from)
            .and_then(|volume| f(&volume.open_root_dir()?));
        let (card, _) = manager.free();
        let ok = result.is_ok();
        if ok {
            let _ = card.set_clock(MAX_CLOCK);
        } else {
            // Maybe it was pulled out: the next one may be another card.
            card.reset();
            self.counters = None;
        }
        self.card = Some(card);
        if CARD_OK.swap(ok, Ordering::Relaxed) != ok {
            match &result {
                Ok(_) => info!("SD card ready"),
                Err(e) => warn!("SD card not usable: {e:?}"),
            }
        }
        result
    }

    /// Saves a photo; without a usable card it is only logged.
    pub fn save(&mut self, kind: Kind, jpeg: &[u8]) {
        let known = self.counters;
        let result = self.with_root(|root| {
            let dir = match root.open_dir(DIR) {
                Err(FsError::NotFound) => {
                    root.make_dir_in_dir(DIR)?;
                    root.open_dir(DIR)?
                }
                dir => dir?,
            };
            let mut counters = match known {
                Some(counters) => counters,
                None => {
                    let mut counters = Counters::default();
                    dir.iterate_dir(|entry| {
                        if let Some(name) =
                            PhotoName::parse(entry.name.base_name(), entry.name.extension())
                        {
                            counters.see(name);
                        }
                        ControlFlow::Continue(())
                    })?;
                    counters
                }
            };
            let Some(name) = counters.next(kind) else {
                return Ok((counters, None));
            };
            let file_name = alloc::format!("{name}");
            let file = dir.open_file_in_dir(file_name.as_str(), Mode::ReadWriteCreate)?;
            file.write(jpeg)?;
            file.close()?;
            Ok((counters, Some(name)))
        });
        match result {
            Ok((counters, name)) => {
                self.counters = Some(counters);
                match name {
                    Some(name) => {
                        SAVED.fetch_add(1, Ordering::Relaxed);
                        info!("saved {DIR}/{name} ({} KiB)", jpeg.len() / 1024);
                    }
                    None => warn!("photo not saved: all file numbers are used"),
                }
            }
            Err(e) => warn!("photo not saved: {e:?}"),
        }
    }

    /// Whether the card has a `SETUP.TXT` that the setup hasn't seen yet.
    pub fn has_new_setup(&mut self) -> bool {
        let pending = self
            .with_root(|root| sd::pending(root, SETUP_FILE))
            .ok()
            .flatten();
        pending.is_some() && pending != self.handled
    }
}
