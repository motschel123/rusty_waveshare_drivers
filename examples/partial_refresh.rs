//! Checks partial refreshes on the 13.3inch e-Paper HAT (K), on a Raspberry Pi.
//!
//! Takes about a minute and leaves this on the panel, on a white background:
//!
//! - a black frame around the whole panel, and text-like lines at the bottom
//! - top row: two black squares, an empty outline, and a checkerboard
//!
//! Anything else is a bug: a missing square or frame was undone by a later
//! update, and a gray shadow in the outline is ghosting.

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::thread::sleep;
    use std::time::Duration;

    use rusty_waveshare_drivers::rpi::{Hat, HatConfig};

    let mut hat = Hat::open(&HatConfig::default())?;
    hat.epd.settings.busy_timeout_ms = Some(30_000);

    // Whatever happens, don't leave the panel under voltage.
    let drawn = draw(&mut hat.epd);
    let asleep = hat.epd.sleep();
    sleep(Duration::from_secs(2)); // needed before cutting the power
    hat.power_off()?;
    drawn?;
    asleep?;
    println!("Done. Wait at least 180 seconds before the next refresh.");
    Ok(())
}

#[cfg(target_os = "linux")]
fn draw(
    epd: &mut rusty_waveshare_drivers::rpi::RpiEpd13in3k,
) -> Result<(), rusty_waveshare_drivers::rpi::RpiEpdError> {
    use std::time::Instant;

    use rusty_waveshare_drivers::epd13in3k::Region;
    use rusty_waveshare_drivers::epd13in3k::protocol::{HEIGHT, WIDTH, value};

    const SCREEN: Region = Region::new(0, 0, WIDTH, HEIGHT);
    const SIZE: u16 = 160;
    const TOP: u16 = 200;
    let square = |x| Region::new(x, TOP, SIZE, SIZE);
    let outline = square(520);

    epd.init()?;
    epd.fill_base(value::WHITE)?;
    epd.init_partial()?;

    let mut update = |name: &str, region: Region, is_black: &dyn Fn(u16, u16) -> bool| {
        let start = Instant::now();
        epd.display_partial(&pixels(region, is_black), region)?;
        println!("{name}: {:.1?}", start.elapsed());
        Ok(())
    };

    // Larger than the C driver can handle
    update("Full screen", SCREEN, &|x, y| {
        let edge = x.min(WIDTH - 1 - x).min(y).min(HEIGHT - 1 - y);
        let lines = (440..600).contains(&y) && (80..880).contains(&x) && y % 20 < 4;
        // Solid black for now
        let in_outline = (520..520 + SIZE).contains(&x) && (TOP..TOP + SIZE).contains(&y);
        (40..48).contains(&edge) || lines || in_outline
    })?;

    update("First square", square(80), &|_, _| true)?;
    update("Second square", square(300), &|_, _| true)?;
    update("Black to white", outline, &|x, y| {
        x.min(y).min(SIZE - 1 - x).min(SIZE - 1 - y) < 4
    })?;
    for step in 0..7 {
        update("Checkerboard", square(740), &|x, y| {
            (x / 20 + y / 20 + step) % 2 == 0
        })?;
    }
    Ok(())
}

/// Packs an image. `is_black` gets coordinates inside the region.
#[cfg(target_os = "linux")]
fn pixels(
    region: rusty_waveshare_drivers::epd13in3k::Region,
    is_black: &dyn Fn(u16, u16) -> bool,
) -> Vec<u8> {
    let byte =
        |x: u16, y: u16| (0..8).fold(0, |byte, bit| byte << 1 | u8::from(!is_black(x + bit, y)));
    (0..region.height)
        .flat_map(|y| (0..region.width).step_by(8).map(move |x| (x, y)))
        .map(|(x, y)| byte(x, y))
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This check needs a Raspberry Pi.");
}
