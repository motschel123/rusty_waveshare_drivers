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
| `flake.nix`, `nix/` | [Packages and a module for NixOS](#nixos) |
| `tests/c_parity.rs` | Compares the bus traffic with the original C driver |
| `tools/epd-runner/` | Runs panel tests on the Raspberry Pi, within safety limits |
| `tools/panel-test/` | Sends these tests from your computer, and measures the photo |
| `tuning/` | [Tuning the panel with a camera](tuning/README.md) |

## Differences to the C driver

- Four gray images use a new waveform with evenly spaced grays. With the original
  one (`Settings::STOCK`), both grays are nearly black.
- Partial refreshes are fixed. The C driver cuts large ones short, and is written in
  a way that can undo an update when the next one is for another area. A new waveform
  doubles their contrast, and keeps older content from fading.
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

## Installation

### Raspberry Pi OS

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

4. Download this project:

   ```bash
   git clone https://github.com/motschel123/rusty_waveshare_drivers.git
   cd rusty_waveshare_drivers
   ```

5. Build the `epaper` command and the library for Python and C. The first build also
   downloads the Rust dependencies.

   ```bash
   cargo build --release -p epaper
   ```

   The command is `target/release/epaper` afterwards.

### NixOS

For a Raspberry Pi 3, 4 or Zero 2 W with 64-bit NixOS. Add the flake to that of your
system:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    epaper.url = "github:motschel123/rusty_waveshare_drivers";
    epaper.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { nixpkgs, epaper, ... }: {
    nixosConfigurations.my-pi = nixpkgs.lib.nixosSystem {
      system = "aarch64-linux";
      modules = [
        ./configuration.nix
        epaper.nixosModules.default
        ({ pkgs, ... }: {
          hardware.epaper.enable = true;
          hardware.epaper.users = [ "alice" ]; # may use the panel without sudo

          # Only for Python
          environment.systemPackages = [
            (pkgs.python3.withPackages (ps: [ ps.epaper ps.pillow ]))
          ];
        })
      ];
    };
  };
}
```

Run `nixos-rebuild switch` and reboot, as this also enables SPI. Then:

```bash
epaper photo.jpg
```

The [options below](#show-any-image) are the same. In Python, `import epaper` works
without further setup.

If you enable SPI in another way, set `hardware.epaper.enableSpi = false`. This is also
needed for a Raspberry Pi 5, which is untested.

To only try the conversion, on Linux or a Mac with Apple silicon:

```bash
nix run github:motschel123/rusty_waveshare_drivers -- photo.jpg --preview preview.png
```

## Show any image

After the [installation](#installation), on the Raspberry Pi:

```bash
target/release/epaper photo.jpg
```

On NixOS, the command is just `epaper`.

The command accepts BMP, GIF, JPEG, PNG, PNM, TIFF and WebP files of any size. It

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

The module [epaper.py](epaper/python/epaper.py) uses the library from
`target/release` and needs no other packages. On NixOS, leave out the first two lines:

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

For [partial refreshes](#partial-refreshes), use `epaper.Panel`:

```python
with epaper.Panel() as panel:
    panel.update("first.png")
    panel.update("second.png")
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

### Partial refreshes

These take about 1.25 instead of 8 seconds and don't flicker, but only show black and
white. They are for content that changes often, such as a clock or a menu. `Panel` keeps
the panel on in between:

| | Python | Rust | C |
|---|---|---|---|
| Switch on | `with epaper.Panel() as panel:` | `Panel::open()` | `epaper_panel_open` |
| Partial refresh | `panel.update(image)` | `panel.update(&picture)` | `epaper_panel_update` |
| Full refresh | `panel.show(image)` | `panel.show(&picture)` | `epaper_panel_show` |
| Switch off | end of the `with` block | `panel.close()` | `epaper_panel_close` |

Always pass the whole image. Only the part that differs from the last one is
refreshed. The first update is a full refresh.

- Do a full refresh now and then, as partial ones leave traces.
- For text and drawings, turn dithering off. Otherwise, a small change can alter the
  dots around it.

In C, with pictures that were converted with `EPAPER_BLACK_WHITE`:

```c
epaper_panel *panel = epaper_panel_open();
int failed = !panel || epaper_panel_update(panel, first) != 0
                    || epaper_panel_update(panel, second) != 0;
if (failed) fprintf(stderr, "%s\n", epaper_last_error());
epaper_panel_close(panel);
```

[clock.py](epaper/python/clock.py) is a complete example. It shows the time for half a
minute:

```bash
python3 epaper/python/clock.py
```

## Demo

The demo and the tests need Waveshare's C driver and sample pictures, which take up
about 1.9 GB. Fetch them in this folder:

```bash
git submodule update --init
```

Then, on the Raspberry Pi:

```bash
cargo run --release --example epd13in3k
```

To use another folder of sample pictures, add `-- PIC_DIR`.

This checks partial refreshes. The start of [its source](examples/partial_refresh.rs)
describes what the panel should show in the end:

```bash
cargo run --release --example partial_refresh
```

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
