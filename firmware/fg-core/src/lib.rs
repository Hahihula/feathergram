//! Feathergram logic that does not touch hardware.
//!
//! Everything here builds for the ESP32-S3 and for a PC, where it is
//! unit-tested: `cargo +stable test -p fg-core --target <host triple>`.

#![no_std]

extern crate alloc;

pub mod burst;
pub mod command;
pub mod lang;
pub mod settings;
pub mod text;

/// Firmware version, from the workspace `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_semver() {
        let parts = VERSION.split('.');
        assert_eq!(parts.clone().count(), 3, "{VERSION}");
        for part in parts {
            assert!(part.parse::<u32>().is_ok(), "{VERSION}");
        }
    }
}
