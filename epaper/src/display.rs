//! Access to the panel on a Raspberry Pi.

use std::error::Error;

use crate::picture::Picture;

/// Shows a picture. Takes about 10 seconds and leaves the panel without power,
/// which keeps the picture.
///
/// Wait at least 180 seconds between two calls, to protect the panel.
#[cfg(target_os = "linux")]
pub fn show(picture: &Picture) -> Result<(), Box<dyn Error>> {
    use crate::picture::Colors;

    let pixels = picture.packed();
    with_panel(|epd| {
        // The waveform was tuned on a panel that starts out white.
        epd.init()?;
        epd.clear()?;
        epd.init_gray4()?;
        match picture.colors() {
            Colors::BlackWhite => epd.display_mono_sharp(&pixels),
            Colors::Gray4 => epd.display_gray4(&pixels),
        }
    })
}

/// Turns the panel white. Do this before storing it.
#[cfg(target_os = "linux")]
pub fn clear() -> Result<(), Box<dyn Error>> {
    with_panel(|epd| {
        epd.init()?;
        epd.clear()
    })
}

#[cfg(target_os = "linux")]
fn with_panel(
    draw: impl FnOnce(
        &mut rusty_waveshare_drivers::rpi::RpiEpd13in3k,
    ) -> Result<(), rusty_waveshare_drivers::rpi::RpiEpdError>,
) -> Result<(), Box<dyn Error>> {
    use std::thread::sleep;
    use std::time::Duration;

    use rusty_waveshare_drivers::rpi::{Hat, HatConfig};

    /// A refresh takes about 5 seconds.
    const BUSY_TIMEOUT_MS: u32 = 30_000;

    let mut hat = Hat::open(&HatConfig::default())?;
    hat.epd.settings.busy_timeout_ms = Some(BUSY_TIMEOUT_MS);

    // Whatever happens, don't leave the panel under voltage.
    let drawn = draw(&mut hat.epd);
    let asleep = hat.epd.sleep();
    sleep(Duration::from_secs(2)); // needed before cutting the power
    hat.power_off()?;
    drawn?;
    asleep?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn show(_: &Picture) -> Result<(), Box<dyn Error>> {
    Err("the panel needs a Raspberry Pi".into())
}

#[cfg(not(target_os = "linux"))]
pub fn clear() -> Result<(), Box<dyn Error>> {
    Err("the panel needs a Raspberry Pi".into())
}
