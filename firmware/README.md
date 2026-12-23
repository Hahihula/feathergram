# Firmware

`no_std` Rust on esp-hal + Embassy for the Seeed XIAO ESP32-S3 Sense.

| Crate | Contents |
|---|---|
| `feathergram/` | the application binary |
| `fg-core/` | logic that does not touch hardware, unit-tested on a PC |
| `fg-net/` | networking: notifier (Telegram), update check |

Board support comes from [`xiao-esp32s3-sense`](https://github.com/Hahihula/xiao-s3-sense-rust-examples)
(git dependency, pinned revision).

## Build

Install the Xtensa toolchain pinned in `rust-toolchain.toml` once, and
[`espflash`](https://github.com/esp-rs/espflash):

```bash
espup install --toolchain-version 1.98.1.0 --name esp-1.98.1 --targets esp32s3
cargo install espflash
```

Then, in this folder:

```bash
source ~/export-esp.sh
cargo build --release
cargo run --release          # flash over USB-C and open the console
```

CMake is needed too (Mbed TLS is compiled from C source).

Setting up and using the prototype: [docs/prototype.md](../docs/prototype.md).

## Tests

The hardware-independent crates run on the host with stable Rust:

```bash
cargo +stable test -p fg-core -p fg-net --target <host triple>   # e.g. aarch64-apple-darwin
```
