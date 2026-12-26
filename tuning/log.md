# Tuning log

## 2026-12-26: four gray levels

Reflectance is relative to the black (0) and white (1) patches of the same photo,
averaged over 5 to 6 patches each and corrected for uneven light. L* assumes the
white and contrast from the panel's datasheet, and a camera gamma of 2.2. Contrast
is white to black as seen by the camera, including reflections on the panel.

Pulses are the frames toward black for light gray, dark gray and black.

| Test | Black | Dark gray | Light gray | White | Contrast |
|---|---|---|---|---|---|
| Stock (C driver) | 0.00 | 0.18 | 0.08 | 1.00 | 2.0 |
| New, pulses 3/7/24 | 0.00 | 0.43 | 0.85 | 1.00 | 4.7 |
| **New, pulses 7/11/24** | 0.00 | 0.17 | 0.44 | 1.00 | 5.0 |
| The same, repeated | 0.00 | 0.18 | 0.45 | 1.00 | 4.4 |
| New, pulses 7/11/18 | 0.00 | 0.15 | 0.42 | 1.00 | 4.6 |
| New, pulses 7/11/24, VCOM 0x1C | 0.00 | 0.23 | 0.50 | 1.00 | 4.8 |

Chosen: 7/11/24 with the stock VCOM and voltages. That is L* 14, 33, 48 and 67.
It takes 128 frames instead of 186 and has no net charge.

- Stock: light gray is darker than dark gray, dithered areas turn solid, and
  1-pixel lines and small text break up.
- The panel's own black/white waveform (`display`) also fades thin lines, smears
  white text on black, and reaches a contrast of 2.6. The new waveform gets 4.7
  with the same black/white image. This led to `display_mono_sharp`.
- Dithering in pixel values makes midtones too bright. `panel-test` now dithers in
  reflectance.

Open points:

- The camera's exposure was automatic. Its effect was corrected within each photo,
  but contrasts of different images are only roughly comparable.
- The gray levels were only measured at room temperature.
- Every test started from a white screen. Ghosting after other images and long-term
  effects weren't tested.

## 2026-12-26: partial refreshes

One black/white test chart as a partial refresh of 960 x 544 pixels, on a white
screen. Pulses are in frames, `+` is toward the new color. Contrast as above.

| Test | Pulses for changed pixels | Contrast |
|---|---|---|
| Stock (C driver) | +3 +10 +5, with short gaps | 2.3 |
| **New** | +18 | 5.1 |
| New, with one flash | +10 -10 +18 | 4.4 |
| New, with a longer flash | +20 -20 +18 | 4.7 |
| For comparison: four gray waveform | | 4.7 |

A single pulse of 18 frames has the best contrast. But `examples/partial_refresh.rs`,
which does 11 updates in a row, showed that older black content fades: driving pixels
to white affects all black pixels in the same columns, also outside of the region.

To compare waveforms for this, one four gray waveform can contain two updates. Each
gray level stands for one history, such as "black, then white". Reflectance relative to
the white next to it, after the second update:

| Second update | Old black above changes to white | Black cells of a checkerboard | Unchanged black elsewhere |
|---|---|---|---|
| Stock (C driver) | 0.69 | 0.94 | 0.55 |
| Single pulse, 18 frames | 0.74 | 0.90 | 0.26 |
| White first, then black | 0.19 | 0.17 | 0.20 |
| **The same, without net charge for unchanged black** | 0.21 | 0.17 | 0.22 |

Chosen: the last one. The pulses take 36 frames in total. Unchanged white pixels aren't
driven.

`examples/partial_refresh.rs` confirmed it, with 11 updates in a row. Darkest part of
the lines and mean of the checkerboard cells, relative to the white next to them:

| | Lines below one change to white | Lines below 7 checkerboard updates | Checkerboard, top to bottom |
|---|---|---|---|
| Single pulse, 18 frames | 0.72 | 0.95 | 0.99 to 0.61 |
| Chosen waveform | 0.06 | 0.30 | 0.25 to 0.19 |

The lines still fade a little after many updates of the same columns, so a full
refresh is needed now and then.

`epaper/python/clock.py` with 30 partial refreshes after a full one: black segments at
0.18 to 0.25 and switched off ones at 0.96 to 1.00, relative to the white above and
below. The full refresh took 7.7 seconds, the partial ones 1.2 to 1.3 (the first 2.3).
