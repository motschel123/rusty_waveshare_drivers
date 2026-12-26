# Tuning the panel with a camera

An agent on your computer tries driver settings on the real panel and checks the
result in a photo:

1. `panel-test` on your computer sends an image and settings over SSH.
2. `epd-runner` on the Raspberry Pi checks them, refreshes the panel, puts it to
   sleep and returns a photo.
3. `panel-test` straightens the photo and measures the gray levels.

## Safety

- The agent's SSH key can only start `epd-runner`. Its user on the Raspberry Pi
  has no password or `sudo`, and can't open network connections.
- `epd-runner` rejects voltages above the panel's rating, and waveforms that are
  too long or leave too much net charge. See `tools/epd-runner/src/limits.rs`.
- Refreshes are at least 180 seconds apart. `panel-test` waits when needed.
- If the panel hangs, `epd-runner` cuts its power after 30 seconds.

This lowers the risk for the panel, but **bad waveforms within the limits could
still wear it out**. Look at the panel now and then.

An agent on your computer can use whatever you can. If your own login on the
Raspberry Pi works without a password, so does the agent's. Don't allow it to run
`ssh`, `scp` or `tools/install-runner.sh`. In Claude Code, that takes `deny`
rules for these commands in `.claude/settings.json`.

## Setup

1. Run the demo from the main README once, to see that the panel works.
2. Mount the camera so that the panel fills the photo. Use constant light without
   reflections or daylight, and put a gray card next to the panel.
3. Install the runner from your computer, with your own login. This also creates
   the agent's SSH key and `tuning/panel-test.toml`:

   ```bash
   tools/install-runner.sh pi@raspberrypi.local
   ```

4. Fix exposure, white balance and focus in `/etc/epd-runner.toml` on the
   Raspberry Pi. The file explains how. White must not be overexposed.
5. Take a photo, and enter the corners of the panel and the points on the gray
   card in `tuning/panel-test.toml`:

   ```bash
   cargo run -p panel-test -- photo
   ```

6. Record a baseline with the original settings:

   ```bash
   cargo run -p panel-test -- run --mode gray4
   ```

Changes to the driver code only reach the panel after you run
`tools/install-runner.sh` again. Settings files don't need that.

## Instructions for the agent

- Copy `tuning/stock.toml`, change the copy, and check it without the panel:
  `cargo run -p panel-test -- check FILE`.
- Test it with `cargo run -p panel-test -- run --mode gray4 --settings FILE`. The
  modes are `mono`, `gray4` and `partial`. Without `--image`, this shows a chart
  and prints how bright its patches are. Allow at least 5 minutes per call.
- Look at `panel.png` and `photo.jpg` in the results folder, not only at the
  numbers. `sent.png` is what the panel should show.
- If the gray card changed since the baseline, the light did too. Don't compare
  these photos.
- Change one thing at a time. Repeat a promising result before relying on it.
- `mono` uses the waveform stored in the panel, so only `border_full` matters.
- Each panel pixel is about 1 to 2 camera pixels wide at 1080p. That is too
  coarse to judge single dots, but fine for the brightness of dithered areas.
- Keep notes of settings and results in `tuning/log.md`.
- Never change the limits, the wait or the installed runner. Ask the user.
- Move good values to `src/epd13in3k/waveform.rs`, and keep `Settings::STOCK` equal
  to the C driver. When the grays change, update `GRAY4` in
  `tools/panel-test/src/dither.rs` too, as dithering relies on them.
