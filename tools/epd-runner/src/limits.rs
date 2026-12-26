//! What a request may ask of the panel.
//!
//! The voltage limits come from the panel's datasheet, sections 6 and 7.3, and
//! the register tables of its controller, the SSD1677. The panel is specified
//! for +-15 V source and 20 V gate voltage. The stock values are already there,
//! so experiments can only go lower. Limits on duration and charge are derived
//! from Waveshare's own waveforms, as the datasheets give none.
//!
//! These limits lower the risk of damage, but can't rule it out.

use std::error::Error;
use std::ops::RangeInclusive;

use rusty_waveshare_drivers::epd13in3k::waveform::{self, Waveform};

use crate::protocol::{Mode, Request};

/// The controller accepts writes at up to 20 MHz.
pub const SPI_CLOCK_HZ: RangeInclusive<u32> = 500_000..=20_000_000;
/// 12 V to 20 V.
pub const GATE_VOLTAGE: RangeInclusive<u8> = 0x07..=0x17;
/// 9 V to 15 V.
pub const VSH1: RangeInclusive<u8> = 0x23..=0x41;
/// 2.4 V to 8.8 V.
pub const VSH2: RangeInclusive<u8> = 0x8E..=0xCE;
/// -9 V to -15 V, even values only.
pub const VSL: RangeInclusive<u8> = 0x1A..=0x32;
/// -0.2 V to -2.0 V, multiples of 4 only. The stock waveforms use -0.6 V and -1.2 V.
pub const VCOM: RangeInclusive<u8> = 0x08..=0x50;
/// Twice the length of the stock four gray waveform.
pub const MAX_FRAMES: u32 = 372;
/// Highest net charge per pixel transition, in volt frames. The stock partial
/// waveform reaches this, while the four gray one is fully balanced.
pub const MAX_IMBALANCE: f64 = 18.0 * 15.0;
/// Larger partial updates are cut short by the driver, like in the C code.
pub const MAX_PARTIAL_LEN: usize = u16::MAX as usize;

/// Rejects requests that could harm the panel or that the driver can't show.
pub fn check(request: &Request) -> Result<(), Box<dyn Error>> {
    if !SPI_CLOCK_HZ.contains(&request.spi_clock_hz) {
        return Err(format!("spi_clock_hz must be in {SPI_CLOCK_HZ:?}").into());
    }

    let len = request.image_len()?;
    if let (Mode::Partial, Some(region)) = (request.mode, request.region) {
        if region[0] % 8 != 0 || region[2] % 8 != 0 {
            return Err("x and width of the region must be multiples of 8".into());
        }
        if len > MAX_PARTIAL_LEN {
            return Err(format!("the region is over {MAX_PARTIAL_LEN} bytes").into());
        }
    }

    let settings = &request.settings;
    for (name, border) in [
        ("border_full", settings.border_full),
        ("border_partial", settings.border_partial),
        ("border_gray4", settings.border_gray4),
    ] {
        check_border(border).map_err(|error| format!("{name}: {error}"))?;
    }
    for (name, waveform) in [("partial", &settings.partial), ("gray4", &settings.gray4)] {
        check_waveform(waveform).map_err(|error| format!("{name}: {error}"))?;
    }
    Ok(())
}

fn check_border(border: u8) -> Result<(), String> {
    // Bits 7-6 select a waveform table, a fixed level, VCOM or high impedance.
    // A fixed level could drive the border with a constant voltage.
    if border >> 6 == 0b01 || border & 0b0011_1000 != 0 {
        return Err(format!("{border:#04x} is not allowed"));
    }
    Ok(())
}

fn check_waveform(waveform: &Waveform) -> Result<(), String> {
    let [vsh1, vsh2, vsl] = waveform.source_voltages;
    for (name, value, range, step) in [
        ("gate_voltage", waveform.gate_voltage, GATE_VOLTAGE, 1),
        ("source_voltages[0] (VSH1)", vsh1, VSH1, 1),
        ("source_voltages[1] (VSH2)", vsh2, VSH2, 1),
        ("source_voltages[2] (VSL)", vsl, VSL, 2),
        ("vcom", waveform.vcom, VCOM, 4),
    ] {
        if !range.contains(&value) || value % step != 0 {
            return Err(format!(
                "{name} is {value:#04x}, but must be in {range:#04x?} and a multiple of {step}"
            ));
        }
    }
    // The other codes aren't documented, and the limits below count in frames.
    if waveform.frame_rates != waveform::GRAY4.frame_rates {
        return Err("frame_rates can't be changed".into());
    }
    if waveform.levels[4] != waveform::GRAY4.levels[4] {
        return Err("levels[4] (VCOM) can't be changed".into());
    }

    let frames = frames(waveform);
    if !(1..=MAX_FRAMES).contains(&frames) {
        return Err(format!(
            "takes {frames} frames, but must take 1 to {MAX_FRAMES}"
        ));
    }
    for table in 0..4 {
        let imbalance = imbalance(waveform, table);
        if imbalance.abs() > MAX_IMBALANCE {
            return Err(format!(
                "levels[{table}] has a net charge of {imbalance:.0} volt frames, \
                 but at most +-{MAX_IMBALANCE} are allowed"
            ));
        }
    }
    Ok(())
}

/// Total length of a waveform in frames.
pub fn frames(waveform: &Waveform) -> u32 {
    phases(waveform, 0).map(|(_, frames)| frames).sum()
}

/// Source voltage summed over all frames, for one of the pixel transitions.
pub fn imbalance(waveform: &Waveform, table: usize) -> f64 {
    let [vsh1, vsh2, vsl] = waveform.source_voltages.map(f64::from);
    phases(waveform, table)
        .map(|(level, frames)| {
            let volts = match level {
                0b00 => 0.0,
                0b01 => 9.0 + (vsh1 - 35.0) * 0.2,
                0b10 => -(9.0 + (vsl - 26.0) * 0.25),
                _ => 2.4 + (vsh2 - 142.0) * 0.1,
            };
            volts * f64::from(frames)
        })
        .sum()
}

/// Level code and total number of frames of every phase.
fn phases(waveform: &Waveform, table: usize) -> impl Iterator<Item = (u8, u32)> + '_ {
    let groups = waveform.levels[table].iter().zip(&waveform.timings);
    groups.flat_map(|(&levels, timing)| {
        let repeats = u32::from(timing[4]) + 1;
        (0..4).map(move |phase| {
            let level = levels >> (6 - 2 * phase) & 0b11;
            (level, u32::from(timing[phase]) * repeats)
        })
    })
}

#[cfg(test)]
mod tests {
    use rusty_waveshare_drivers::epd13in3k::Settings;

    use super::*;

    fn error(change: impl Fn(&mut Request)) -> String {
        let mut request = Request::new(Mode::Gray4);
        change(&mut request);
        check(&request).unwrap_err().to_string()
    }

    #[test]
    fn accepts_the_default_and_stock_settings() {
        check(&Request::new(Mode::Gray4)).unwrap();
        let mut stock = Request::new(Mode::Gray4);
        stock.settings = Settings::STOCK;
        check(&stock).unwrap();
        check(&Request::new(Mode::Mono)).unwrap();
        check(&Request::new(Mode::Photo)).unwrap();
        assert_eq!(frames(&waveform::GRAY4_STOCK), 186);
        assert_eq!(frames(&waveform::PARTIAL), 20);
        for table in 0..4 {
            assert_eq!(imbalance(&waveform::GRAY4_STOCK, table), 0.0);
        }
        assert_eq!(imbalance(&waveform::PARTIAL, 1), -MAX_IMBALANCE);
        assert_eq!(imbalance(&waveform::PARTIAL, 2), MAX_IMBALANCE);
    }

    #[test]
    fn rejects_voltages_above_the_panel_rating() {
        assert!(error(|r| r.settings.gray4.gate_voltage = 0x18).contains("gate_voltage"));
        assert!(error(|r| r.settings.gray4.source_voltages[0] = 0x42).contains("VSH1"));
        assert!(error(|r| r.settings.gray4.source_voltages[1] = 0x41).contains("VSH2"));
        assert!(error(|r| r.settings.gray4.source_voltages[2] = 0x34).contains("VSL"));
        assert!(error(|r| r.settings.gray4.source_voltages[2] = 0x31).contains("multiple of 2"));
        assert!(error(|r| r.settings.gray4.vcom = 0x54).contains("vcom"));
        // Also if the waveform isn't used by the requested mode
        assert!(error(|r| r.settings.partial.gate_voltage = 0xFF).contains("partial"));
    }

    #[test]
    fn rejects_harmful_waveforms() {
        assert!(error(|r| r.settings.gray4.timings[0] = [255; 5]).contains("frames"));
        assert!(error(|r| r.settings.gray4.timings = [[0; 5]; 10]).contains("frames"));
        assert!(error(|r| r.settings.gray4.levels[3][0] = 0x55).contains("net charge"));
        assert!(error(|r| r.settings.gray4.levels[4][0] = 0x40).contains("VCOM"));
        assert!(error(|r| r.settings.gray4.frame_rates[0] = 0x11).contains("frame_rates"));
        assert!(error(|r| r.settings.border_gray4 = 0x50).contains("border_gray4"));
    }

    #[test]
    fn rejects_unsuitable_transfers() {
        assert!(error(|r| r.spi_clock_hz = 20_000_001).contains("spi_clock_hz"));
        assert!(error(|r| r.region = Some([0, 0, 8, 8])).contains("only partial"));
        assert!(error(|r| r.mode = Mode::Partial).contains("needs a region"));
        for (region, message) in [
            ([4, 0, 8, 8], "multiples of 8"),
            ([0, 0, 960, 680], "over 65535 bytes"),
            ([960, 0, 8, 8], "outside"),
        ] {
            let error = error(|r| {
                r.mode = Mode::Partial;
                r.region = Some(region);
            });
            assert!(error.contains(message), "{error}");
        }
    }
}
