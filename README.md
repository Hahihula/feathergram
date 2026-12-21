# Feathergram

An open-source, 3D-printed smart bird feeder. A platform feeder holds two removable,
interchangeable parts: a **feed tray** and a **camera cartridge** with a Seeed XIAO
ESP32-S3 Sense (for now). When a bird lands, the camera takes a burst of photos, stores them on the
microSD card and sends them to your Telegram chat.

Made for makers with a 3D printer and little or no embedded-programming experience: print,
assemble, flash from the browser, configure with a text file on the SD card.

> Work in progress: nothing is ready to build yet.

## Repository

| Folder | Contents |
|---|---|
| [`firmware/`](firmware/) | `no_std` Rust firmware (esp-hal, Embassy) |
| [`webflasher/`](webflasher/) | browser flasher (esptool-js, Web Serial) |
| [`cad/`](cad/) | printed parts (SolidCraft, STEP, 3MF/STL) |
| [`hardware/`](hardware/) | wiring, BOM, power notes |
| [`docs/`](docs/) | documentation; [design documents](docs/design/README.md) |

## Links

- Design: [architecture](docs/design/01-architecture.md), [firmware](docs/design/03-firmware.md),
  [roadmap](docs/design/07-roadmap.md)
- Board support: [xiao-s3-sense-rust-examples](https://github.com/Hahihula/xiao-s3-sense-rust-examples)

## License

[MIT](LICENSE) for everything: firmware, CAD and docs.
