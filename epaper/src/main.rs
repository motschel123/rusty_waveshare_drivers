//! Shows an image on the panel.

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use epaper::{Colors, Fit, Options, Picture, Rotation};

/// Show an image on the 13.3inch e-Paper HAT (K)
#[derive(Parser)]
struct Cli {
    /// BMP, GIF, JPEG, PNG, PNM, TIFF or WebP file of any size
    #[arg(required_unless_present = "clear")]
    image: Option<PathBuf>,
    #[arg(long, default_value = "gray4")]
    colors: CliColors,
    /// What to do if the image has other proportions than the panel
    #[arg(long, default_value = "contain")]
    fit: CliFit,
    /// Rotate clockwise
    #[arg(long, value_name = "DEGREES", default_value = "0")]
    rotate: CliRotation,
    /// Use the nearest shade for each pixel instead of dithering
    #[arg(long)]
    no_dither: bool,
    /// Store the result as an image instead of using the panel. Works on any computer
    #[arg(long, value_name = "PNG_FILE")]
    preview: Option<PathBuf>,
    /// Turn the panel white, for example to store it
    #[arg(long, exclusive = true)]
    clear: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliColors {
    /// Black and white
    Bw,
    /// Black, dark gray, light gray and white
    Gray4,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliFit {
    /// Show all of the image, with white borders
    Contain,
    /// Fill the panel and crop the image
    Cover,
    /// Fill the panel and distort the image
    Stretch,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliRotation {
    #[value(name = "0")]
    None,
    #[value(name = "90")]
    Degrees90,
    #[value(name = "180")]
    Degrees180,
    #[value(name = "270")]
    Degrees270,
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
    let Some(image) = &cli.image else {
        return epaper::clear();
    };
    let options = Options {
        colors: match cli.colors {
            CliColors::Bw => Colors::BlackWhite,
            CliColors::Gray4 => Colors::Gray4,
        },
        fit: match cli.fit {
            CliFit::Contain => Fit::Contain,
            CliFit::Cover => Fit::Cover,
            CliFit::Stretch => Fit::Stretch,
        },
        rotation: match cli.rotate {
            CliRotation::None => Rotation::None,
            CliRotation::Degrees90 => Rotation::Degrees90,
            CliRotation::Degrees180 => Rotation::Degrees180,
            CliRotation::Degrees270 => Rotation::Degrees270,
        },
        dither: !cli.no_dither,
    };
    let picture = Picture::open(image, &options)?;
    match &cli.preview {
        Some(path) => Ok(picture.preview().save(path)?),
        None => epaper::show(&picture),
    }
}
