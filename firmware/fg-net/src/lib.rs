//! Feathergram networking: the notifier (Telegram) and the update check, on
//! top of the `xiao-esp32s3-sense-app` helpers.
//!
//! Hardware-independent parts build for a PC too and are unit-tested there:
//! `cargo +stable test -p fg-net --target <host triple>`.

#![no_std]
