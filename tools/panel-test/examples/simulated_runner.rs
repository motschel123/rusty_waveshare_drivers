//! Stands in for epd-runner on the Raspberry Pi. It handles requests with the
//! same code, but draws the photo instead of using a panel and a camera.
//!
//! Usage: `simulated_runner STATE_DIR MIN_INTERVAL_SECS`

use std::error::Error;
use std::io::{Cursor, stdin, stdout};
use std::path::PathBuf;

use epd_runner::config::{Camera, Config};
use epd_runner::protocol::{Job, Mode};
use epd_runner::{Rig, serve};
use image::{GrayImage, ImageFormat, Luma};
use panel_test::perspective::{Homography, Point, warp};
use rusty_waveshare_drivers::epd13in3k::protocol::{HEIGHT, WIDTH};

const PHOTO_SIZE: (u32, u32) = (1920, 1080);
/// Must match the corners in `tests/round_trip.rs`.
const CORNERS: [Point; 4] = [
    [310.0, 95.0],
    [1640.0, 120.0],
    [1600.0, 1010.0],
    [350.0, 1030.0],
];
/// Photo brightness of black, dark gray, light gray and white.
const REFLECTANCE: [u8; 4] = [40, 80, 150, 200];

struct Simulation {
    panel: GrayImage,
}

impl Rig for Simulation {
    fn refresh(&mut self, job: &Job) -> Result<(), Box<dyn Error>> {
        let ([left, top, width, _], bits) = match (job.request.mode, job.request.region) {
            (Mode::Gray4, _) => ([0, 0, WIDTH, HEIGHT], 2),
            (_, region) => (region.unwrap_or([0, 0, WIDTH, HEIGHT]), 1),
        };
        let pixels = job.image.iter().flat_map(|byte| {
            (0..8 / bits).map(move |i| byte >> (8 - bits * (i + 1)) & ((1 << bits) - 1))
        });
        for (i, pixel) in pixels.enumerate() {
            let shade = if bits == 1 { pixel * 3 } else { pixel };
            let (x, y) = (i as u32 % u32::from(width), i as u32 / u32::from(width));
            let color = Luma([REFLECTANCE[usize::from(shade)]]);
            self.panel
                .put_pixel(x + u32::from(left), y + u32::from(top), color);
        }
        Ok(())
    }

    fn photo(&mut self) -> Result<Vec<u8>, Box<dyn Error>> {
        let (width, height) = (f64::from(WIDTH), f64::from(HEIGHT));
        let panel = [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]];
        let mapping = Homography::between(CORNERS, panel).ok_or("bad corners")?;
        let photo = warp(&self.panel, &mapping, PHOTO_SIZE, 100);
        let mut file = Cursor::new(Vec::new());
        photo.write_to(&mut file, ImageFormat::Jpeg)?;
        Ok(file.into_inner())
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let config = Config {
        state_dir: PathBuf::from(args.next().ok_or("missing STATE_DIR")?),
        min_interval_secs: args.next().ok_or("missing MIN_INTERVAL_SECS")?.parse()?,
        camera: Camera {
            device: PathBuf::new(),
            width: PHOTO_SIZE.0,
            height: PHOTO_SIZE.1,
            skip_frames: 0,
            controls: Vec::new(),
        },
    };
    let white = Luma([REFLECTANCE[3]]);
    let mut rig = Simulation {
        panel: GrayImage::from_pixel(WIDTH.into(), HEIGHT.into(), white),
    };
    serve(stdin().lock(), stdout().lock(), &config, &mut rig)
}
