# Rusty Waveshare drivers

Rust ports of Waveshare's e-Paper C drivers. So far: the
[13.3inch e-Paper HAT (K)](https://www.waveshare.com/wiki/13.3inch_e-Paper_HAT_(K)), 960 x 680.

| Path | Contents |
|---|---|
| `src/epd13in3k/protocol.rs` | Commands, register values, timings, SPI settings |
| `src/epd13in3k/waveform.rs` | Partial and four gray waveforms, with their voltages |
| `src/epd13in3k/mod.rs` | The driver, on top of `embedded-hal` 1.0 |
| `src/rpi.rs` | Raspberry Pi pins, SPI and GPIO setup |
| `epaper/` | [Shows any image](#show-any-image), from the command line, Rust, Python or C |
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

Waveshare's sample picture `13in3k_Scale.bmp` on the same panel:

| Original file | C driver's settings |
|---|---|
| ![Original file](docs/comparison/original.jpg) | ![C driver's settings](docs/comparison/stock.jpg) |
| **New settings, same pixels** | **New settings, with dithering** |
| ![New settings, same pixels](docs/comparison/new.jpg) | ![New settings, with dithering](docs/comparison/new-dithered.jpg) |

The second and third picture use the same four gray levels per pixel, reduced like in
Waveshare's demo. Only the waveform differs. The last one is what the `epaper` command
shows by default. These are webcam photos with automatic exposure, straightened,
cropped and converted to grayscale, but not edited otherwise.

## Raspberry Pi setup

For a Raspberry Pi 2 or newer with 32-bit or 64-bit Raspberry Pi OS.

1. Install a C compiler, which Rust needs for linking, and git:

   ```bash
   sudo apt install build-essential git curl
   ```

2. Install Rust 1.89 or newer with [rustup](https://rustup.rs), then open a new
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

## Show any image

On the Raspberry Pi, from this folder:

```bash
cargo build --release -p epaper
```

```bash
target/release/epaper photo.jpg
```

This accepts BMP, GIF, JPEG, PNG, PNM, TIFF and WebP files of any size. It

- applies the color profile and the orientation stored in the file,
- scales the image to 960 x 680 and puts transparent areas on white,
- fits its tones into the range between the panel's black and white,
- and dithers it with the grays measured on the panel.

HEIC photos from iPhones have to be converted to JPEG first.

| Option | Values |
|---|---|
| `--colors` | `gray4` (default): four gray levels, best for photos<br>`bw`: black and white |
| `--fit` | `contain` (default): show all of the image, with white borders<br>`cover`: fill the panel and crop the image<br>`stretch`: fill the panel and distort the image |
| `--rotate` | `0` (default), `90`, `180` or `270` degrees clockwise |
| `--no-dither` | Use the nearest shade for each pixel. For images that are already dithered |
| `--preview FILE.png` | Store the result instead of using the panel. Works on any computer |
| `--clear` | Turn the panel white, for example to store it. Needs no image |

For example, to fill the panel with a black and white version:

```bash
target/release/epaper photo.jpg --colors bw --fit cover
```

Wait at least 180 seconds between two images, to protect the panel. The picture
stays without power.

### Python

Build as above. The module [epaper.py](epaper/python/epaper.py) uses the library
from `target/release` and needs no other packages:

```python
import sys
sys.path.insert(0, "/path/to/rusty_waveshare_drivers/epaper/python")

import epaper

epaper.show("photo.jpg")
# or, with options:
# epaper.show("photo.jpg", colors="bw", fit="cover", rotate=90)
```

Instead of a path, `show` also takes the bytes of an image file or a
[Pillow](https://python-pillow.org) image, so you can draw your own:

```python
from PIL import Image, ImageDraw

image = Image.new("L", (epaper.WIDTH, epaper.HEIGHT), 255)
ImageDraw.Draw(image).text((40, 40), "Hello", fill=0, font_size=80)
epaper.show(image)
```

`epaper.preview` takes the same arguments and returns the pixels instead. To move
the library elsewhere, set the environment variable `EPAPER_LIB` to its path.

### Rust

```rust
use epaper::{Colors, Fit, Options, Picture};

let options = Options {
    colors: Colors::BlackWhite,
    fit: Fit::Cover,
    ..Options::default()
};
epaper::show(&Picture::open("photo.jpg", &options)?)?;
```

### C and other languages

Any language that can call C functions can use `target/release/libepaper.so`.
[epaper.h](epaper/include/epaper.h) describes the functions.

```c
#include <stdio.h>
#include "epaper.h"

int main(void) {
    epaper_options options = {.colors = EPAPER_GRAY4, .fit = EPAPER_COVER};
    epaper_picture *picture = epaper_picture_open("photo.jpg", &options);
    int failed = !picture || epaper_show(picture) != 0;
    if (failed) fprintf(stderr, "%s\n", epaper_last_error());
    epaper_picture_free(picture);
    return failed;
}
```

```bash
cc show.c -Iepaper/include -Ltarget/release -lepaper -Wl,-rpath,"$PWD/target/release" -o show
```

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

Add `--workspace` to include the image conversion and the tools for tuning. The
Python module has its own test:

```bash
cargo build --release -p epaper && python3 epaper/python/test_epaper.py
```

The parity tests compare the port with the C driver, using `Settings::STOCK`.
Changes to the default settings don't affect them.

## License

Copyright (C) 2026 Marcel Schöckel

This program is free software: you can redistribute it and/or modify it under the
terms of the GNU General Public License as published by the Free Software Foundation,
either version 3 of the License, or (at your option) any later version. It comes
WITHOUT ANY WARRANTY. See [LICENSE](LICENSE) for details.

`src/epd13in3k`, `src/rpi.rs` and `examples/epd13in3k` are ported from
[Waveshare's e-Paper library](https://github.com/waveshare/e-Paper). The original is
under the terms in [LICENSE-WAVESHARE](LICENSE-WAVESHARE), which have to be kept in
copies. The `e-Paper` submodule and the picture shown in `docs/comparison` aren't
covered by the license of this project.
