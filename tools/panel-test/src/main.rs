//! Shows an image on the panel, and fetches and measures a photo of it.

use std::error::Error;
use std::fs;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Args, Parser, Subcommand, ValueEnum};
use epaper::dither::{GRAY4, MONO, pack, quantize, targets};
use epaper::{Colors, Fit, Options, Picture};
use epd_runner::limits;
use epd_runner::protocol::{Job, Mode, Reply, Request};
use image::GrayImage;
use image::imageops;
use panel_test::chart::{self, Patch};
use panel_test::perspective::{Homography, Point, warp};
use rusty_waveshare_drivers::epd13in3k::Settings;
use rusty_waveshare_drivers::epd13in3k::protocol::{HEIGHT, WIDTH};
use serde::{Deserialize, Serialize};

const PANEL_SIZE: (u32, u32) = (WIDTH as u32, HEIGHT as u32);
/// Largest photo accepted from the Raspberry Pi.
const MAX_PHOTO_LEN: usize = 32 * 1024 * 1024;

/// Test images and driver settings on the real panel.
#[derive(Parser)]
struct Cli {
    /// Connection and camera position
    #[arg(long, default_value = "tuning/panel-test.toml")]
    config: PathBuf,
    /// Folder for the results
    #[arg(long, default_value = "tuning/runs")]
    out: PathBuf,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Show an image and take a photo
    Run(RunArgs),
    /// Only take a photo
    Photo,
    /// Check a settings file against the safety limits, without the panel
    Check { settings: PathBuf },
}

#[derive(Args)]
struct RunArgs {
    #[arg(long)]
    mode: DisplayMode,
    /// Driver settings to try (default: those of the Rust driver)
    #[arg(long)]
    settings: Option<PathBuf>,
    /// Image file, cropped to fill the panel (default: the test chart)
    #[arg(long)]
    image: Option<PathBuf>,
    /// Use the nearest level for each pixel instead of dithering
    #[arg(long)]
    no_dither: bool,
    /// X,Y,WIDTH,HEIGHT of the part to update in partial mode
    #[arg(long, value_delimiter = ',')]
    region: Option<Vec<u16>>,
    #[arg(long)]
    spi_clock_hz: Option<u32>,
}

#[derive(Clone, Copy, ValueEnum)]
enum DisplayMode {
    Mono,
    Gray4,
    Partial,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    /// Program that connects to epd-runner, with its arguments.
    command: Vec<String>,
    /// Position of the panel in the photo.
    corners: Option<Corners>,
    /// Points on a gray card next to the panel.
    #[serde(default)]
    reference_points: Vec<Point>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Corners {
    top_left: Point,
    top_right: Point,
    bottom_right: Point,
    bottom_left: Point,
}

/// What is stored as `result.json`.
#[derive(Serialize)]
struct Report<'a> {
    image: Option<&'a Path>,
    dithered: bool,
    request: &'a Request,
    reference_brightness: &'a [f64],
    patches: &'a [Patch],
}

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> Result<(), Box<dyn Error>> {
    match &cli.action {
        Action::Check { settings } => {
            let mut request = Request::new(Mode::Mono);
            request.settings = read_toml(settings)?;
            limits::check(&request)?;
            for (name, waveform) in [
                ("partial", &request.settings.partial),
                ("gray4", &request.settings.gray4),
            ] {
                let charge: Vec<_> = (0..4)
                    .map(|table| limits::imbalance(waveform, table).round())
                    .collect();
                let frames = limits::frames(waveform);
                println!("{name}: {frames} frames, net charge {charge:?} volt frames");
            }
            println!("Within the limits");
            Ok(())
        }
        Action::Photo => {
            let config: Config = read_toml(&cli.config)?;
            let job = Job {
                request: Request::new(Mode::Photo),
                image: Vec::new(),
            };
            let photo = fetch(&config, &job)?;
            let folder = create_run_folder(&cli.out, "photo")?;
            process_photo(&config, &folder, &photo)?;
            println!("Results: {}", folder.display());
            Ok(())
        }
        Action::Run(args) => run_test(cli, args),
    }
}

fn run_test(cli: &Cli, args: &RunArgs) -> Result<(), Box<dyn Error>> {
    let config: Config = read_toml(&cli.config)?;
    let (mode, name, shades, bits_per_pixel) = match args.mode {
        DisplayMode::Mono => (Mode::Mono, "mono", MONO, 1),
        DisplayMode::Gray4 => (Mode::Gray4, "gray4", GRAY4, 2),
        DisplayMode::Partial => (Mode::Partial, "partial", MONO, 1),
    };

    let mut request = Request::new(mode);
    if let Some(path) = &args.settings {
        request.settings = read_toml::<Settings>(path)?;
    }
    if let Some(clock) = args.spi_clock_hz {
        request.spi_clock_hz = clock;
    }
    request.region = args
        .region
        .as_ref()
        .map(|region| region.as_slice().try_into())
        .transpose()
        .map_err(|_| "--region needs X,Y,WIDTH,HEIGHT")?;
    // The Raspberry Pi checks this again. Doing so here saves a connection.
    limits::check(&request)?;

    let mut sent = match &args.image {
        Some(path) => {
            let options = Options {
                colors: if bits_per_pixel == 1 {
                    Colors::BlackWhite
                } else {
                    Colors::Gray4
                },
                fit: Fit::Cover,
                dither: !args.no_dither,
                ..Options::default()
            };
            Picture::open(path, &options)?.preview().clone()
        }
        None => quantize(
            &targets(&chart::draw(shades), shades),
            shades,
            !args.no_dither,
        ),
    };
    if let Some([x, y, width, height]) = request.region.map(|region| region.map(u32::from)) {
        sent = imageops::crop_imm(&sent, x, y, width, height).to_image();
    }
    let job = Job {
        image: pack(&sent, bits_per_pixel),
        request,
    };
    let photo = fetch(&config, &job)?;

    let folder = create_run_folder(&cli.out, name)?;
    sent.save(folder.join("sent.png"))?;
    let (panel, reference_brightness) = process_photo(&config, &folder, &photo)?;
    let patches = match panel {
        Some(panel) if args.image.is_none() && mode != Mode::Partial => {
            chart::measure(&panel, shades)
        }
        _ => Vec::new(),
    };
    let report = Report {
        image: args.image.as_deref(),
        dithered: !args.no_dither,
        request: &job.request,
        reference_brightness: &reference_brightness,
        patches: &patches,
    };
    let json = serde_json::to_string_pretty(&report)?;
    fs::write(folder.join("result.json"), json)?;

    if !patches.is_empty() {
        println!("patch      sent  photo  deviation  relative  ideal");
        for patch in &patches {
            println!(
                "{:<9} {:>5} {:>6.1} {:>10.1} {:>9.3} {:>6.3}",
                patch.kind,
                patch.sent,
                patch.photo,
                patch.deviation,
                patch.relative,
                f64::from(patch.sent) / 255.0
            );
        }
    }
    println!("Results: {}", folder.display());
    Ok(())
}

fn read_toml<T: for<'a> Deserialize<'a>>(path: &Path) -> Result<T, Box<dyn Error>> {
    let context = |error: &dyn Error| format!("{}: {error}", path.display());
    let text = fs::read_to_string(path).map_err(|error| context(&error))?;
    Ok(toml::from_str(&text).map_err(|error| context(&error))?)
}

/// Sends a job to the Raspberry Pi and returns the photo.
fn fetch(config: &Config, job: &Job) -> Result<Vec<u8>, Box<dyn Error>> {
    let (program, arguments) = config
        .command
        .split_first()
        .ok_or("the command in the config is empty")?;
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{program}: {error}"))?;

    // The runner can reject a request before reading all of it. Its reply has
    // the reason then, so a failed write only matters without one.
    let stdin = child.stdin.take().ok_or("no connection")?;
    let written = job.write_to(stdin);
    let mut stdout = BufReader::new(child.stdout.take().ok_or("no connection")?);
    let reply = Reply::read_from(&mut stdout);
    let mut photo = Vec::new();
    if let Ok(Reply::Photo { len }) = reply {
        if len > MAX_PHOTO_LEN {
            return Err("the photo is too large".into());
        }
        stdout.take(len as u64).read_to_end(&mut photo)?;
        if photo.len() != len {
            return Err("the connection was lost during the photo".into());
        }
    }
    let status = child.wait()?;
    match reply {
        Ok(Reply::Photo { .. }) => {
            written?;
            Ok(photo)
        }
        Ok(Reply::Error(message)) => Err(format!("from the Raspberry Pi: {message}").into()),
        Err(_) => Err(format!("no reply from the Raspberry Pi ({program}: {status})").into()),
    }
}

/// Stores the photo and the straightened panel. Returns the latter, and the
/// brightness of the gray card.
fn process_photo(
    config: &Config,
    folder: &Path,
    photo: &[u8],
) -> Result<(Option<GrayImage>, Vec<f64>), Box<dyn Error>> {
    fs::write(folder.join("photo.jpg"), photo)?;
    let photo = image::load_from_memory(photo)?.into_luma8();

    let reference_brightness = config
        .reference_points
        .iter()
        .map(|&point| brightness_around(&photo, point))
        .collect::<Result<Vec<_>, _>>()?;
    if !reference_brightness.is_empty() {
        println!("Gray card: {reference_brightness:.1?}");
    }

    let Some(corners) = &config.corners else {
        println!("Set the corners in the config to straighten and measure photos");
        return Ok((None, reference_brightness));
    };
    let (width, height) = (f64::from(WIDTH), f64::from(HEIGHT));
    let mapping = Homography::between(
        [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]],
        [
            corners.top_left,
            corners.top_right,
            corners.bottom_right,
            corners.bottom_left,
        ],
    )
    .ok_or("the corners in the config don't form a quadrilateral")?;
    let panel = warp(&photo, &mapping, PANEL_SIZE, 0);
    panel.save(folder.join("panel.png"))?;
    Ok((Some(panel), reference_brightness))
}

/// Mean brightness in a small square.
fn brightness_around(photo: &GrayImage, [x, y]: Point) -> Result<f64, Box<dyn Error>> {
    const RADIUS: f64 = 10.0;
    let inside = x >= RADIUS
        && y >= RADIUS
        && x + RADIUS < f64::from(photo.width())
        && y + RADIUS < f64::from(photo.height());
    if !inside {
        return Err(format!("reference point [{x}, {y}] is outside the photo").into());
    }
    let size = 2 * RADIUS as u32;
    let square =
        imageops::crop_imm(photo, (x - RADIUS) as u32, (y - RADIUS) as u32, size, size).to_image();
    let sum: u32 = square.iter().map(|&value| u32::from(value)).sum();
    Ok(f64::from(sum) / f64::from(size * size))
}

fn create_run_folder(out: &Path, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let folder = out.join(format!("{time}-{name}"));
    fs::create_dir_all(&folder)?;
    Ok(folder)
}
