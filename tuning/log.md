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
