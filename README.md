# Rusty Waveshare drivers

Rust ports of Waveshare's e-Paper C drivers. So far: the
[13.3inch e-Paper HAT (K)](https://www.waveshare.com/wiki/13.3inch_e-Paper_HAT_(K)), 960 x 680.

| Path | Contents |
|---|---|
| `src/epd13in3k/protocol.rs` | Commands, register values, timings, SPI settings |
| `src/epd13in3k/waveform.rs` | Partial and four gray waveforms, with their voltages |
| `src/epd13in3k/mod.rs` | The driver, on top of `embedded-hal` 1.0 |
| `src/rpi.rs` | Raspberry Pi pins, SPI and GPIO setup |
| `examples/epd13in3k/` | Demo for the Raspberry Pi |
| `tests/c_parity.rs` | Compares the bus traffic with the original C driver |
| `tools/epd-runner/` | Runs panel tests on the Raspberry Pi, within safety limits |
| `tools/panel-test/` | Sends these tests from your computer, and measures the photo |
| `tuning/` | [Tuning the panel with a camera](tuning/README.md) |

## Differences to the C driver

- Four gray images use a new waveform with evenly spaced grays. With the original
  one (`Settings::STOCK`), both grays are nearly black.
- `display_mono_sharp` shows black/white images with this waveform too. Fine lines,
  small text and dithering are much clearer than with `display`.

[tuning/log.md](tuning/log.md) has the measurements.

## Raspberry Pi setup

For a Raspberry Pi 2 or newer with 32-bit or 64-bit Raspberry Pi OS.

1. Install a C compiler, which Rust needs for linking, and git:

   ```bash
   sudo apt install build-essential git curl
   ```

2. Install Rust 1.87 or newer with [rustup](https://rustup.rs), then open a new
   terminal. The `apt` packages of Raspberry Pi OS Bookworm and Trixie are too old.

   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

3. Enable SPI, then reboot:

   ```bash
   sudo raspi-config nonint do_spi 0
   sudo reboot
   ```

   `/dev/spidev0.0` should exist afterwards.

4. In this folder, fetch Waveshare's C driver and sample pictures, which the
   tests and the demo use. They take up about 1.9 GB.

   ```bash
   git submodule update --init
   ```

Cargo downloads the Rust dependencies during the first build.

## Demo

On the Raspberry Pi, from this folder:

```bash
cargo run --release --example epd13in3k
```

To use another folder of sample pictures, add `-- PIC_DIR`.

## Tests

These run without a panel, on any machine with a C compiler and the `e-Paper`
submodule:

```bash
cargo test
```

Add `--workspace` to include the tools for tuning.

The parity tests compare the port with the C driver, using `Settings::STOCK`.
Changes to the default settings don't affect them.
