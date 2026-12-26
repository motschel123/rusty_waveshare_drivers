//! Demo for the 13.3inch e-Paper HAT (K) on a Raspberry Pi. Follows Waveshare's
//! `EPD_13in3k_test.c`, without the drawings made by their GUI library.
//!
//! Usage: `epd13in3k [PIC_DIR]`, with Waveshare's `pic` folder by default.

#[cfg(target_os = "linux")]
mod bmp;

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::PathBuf;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use rusty_waveshare_drivers::epd13in3k::Region;
    use rusty_waveshare_drivers::rpi::{Hat, HatConfig};

    const PAUSE: Duration = Duration::from_secs(3);

    let pictures = std::env::args_os().nth(1).map_or_else(
        || PathBuf::from("e-Paper/RaspberryPi_JetsonNano/c/pic"),
        PathBuf::from,
    );
    // Load everything first, so that a bad file can't leave the panel powered.
    let mono = bmp::read_mono(&pictures.join("13in3.bmp"))?;
    let gray4 = bmp::read_gray4(&pictures.join("13in3k_Scale.bmp"))?;

    let mut hat = Hat::open(&HatConfig::default())?;
    let epd = &mut hat.epd;

    println!("Clear");
    epd.init()?;
    let start = Instant::now();
    epd.clear()?;
    println!("Took {:.1?}", start.elapsed());

    println!("Black/white image");
    epd.display_base(&mono)?;
    sleep(PAUSE);

    println!("Partial refresh");
    epd.init_partial()?;
    let region = Region::new(10, 150, 200, 50);
    let len = region.buffer_len().expect("region is on the panel");
    for step in 1..=10 {
        // A black bar that grows from the top
        let black = len * step / 10;
        let mut image = vec![0xFF; len];
        image[..black].fill(0x00);
        epd.display_partial(&image, region)?;
        sleep(Duration::from_millis(500));
    }

    println!("Four gray image");
    epd.init_gray4()?;
    epd.display_gray4(&gray4)?;
    sleep(PAUSE);

    println!("Clear and sleep");
    epd.init()?;
    epd.clear()?;
    epd.sleep()?;
    sleep(Duration::from_secs(2)); // needed before cutting the power
    hat.power_off()?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This demo needs a Raspberry Pi.");
}
