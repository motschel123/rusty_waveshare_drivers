//! Conversion of any image into one for the panel.

use std::error::Error;
use std::fs;
use std::io::Cursor;
use std::path::Path;

use image::imageops::{self, FilterType};
use image::metadata::Orientation;
use image::{
    ColorType, DynamicImage, GrayImage, ImageBuffer, ImageDecoder, ImageReader, Luma, Primitive,
    Rgba, RgbaImage,
};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformExecutor, TransformOptions};

use crate::dither::{self, Shade, Targets};
use crate::{HEIGHT, WIDTH};

/// The shades to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Colors {
    BlackWhite,
    /// Black, dark gray, light gray and white. Best for photos.
    #[default]
    Gray4,
}

impl Colors {
    fn shades(self) -> &'static [Shade] {
        match self {
            Self::BlackWhite => dither::MONO,
            Self::Gray4 => dither::GRAY4,
        }
    }

    fn bits_per_pixel(self) -> u32 {
        match self {
            Self::BlackWhite => 1,
            Self::Gray4 => 2,
        }
    }
}

/// How an image with other proportions fills the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fit {
    /// Show all of the image, with white borders.
    #[default]
    Contain,
    /// Fill the panel and crop the image.
    Cover,
    /// Fill the panel and distort the image.
    Stretch,
}

/// Clockwise rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rotation {
    #[default]
    None,
    Degrees90,
    Degrees180,
    Degrees270,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub colors: Colors,
    pub fit: Fit,
    /// Applied after the orientation stored in the file, for example by a camera.
    pub rotation: Rotation,
    /// Mix the shades to show those in between. Turn it off for images that
    /// already use only the shades of the panel.
    pub dither: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            colors: Colors::default(),
            fit: Fit::default(),
            rotation: Rotation::default(),
            dither: true,
        }
    }
}

/// An image that is ready for the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    colors: Colors,
    preview: GrayImage,
}

/// Light from 0 for black to 1 for white, not gamma encoded.
type Light = ImageBuffer<Luma<f32>, Vec<f32>>;

impl Picture {
    /// Converts an image file. See [`Picture::decode`].
    pub fn open(path: impl AsRef<Path>, options: &Options) -> Result<Self, Box<dyn Error>> {
        let path = path.as_ref();
        fs::read(path)
            .map_err(Into::into)
            .and_then(|file| Self::decode(&file, options))
            .map_err(|error| format!("{}: {error}", path.display()).into())
    }

    /// Converts the content of a BMP, GIF, JPEG, PNG, PNM, TIFF or WebP file. This
    /// respects its color profile and orientation. Of animations, it uses the
    /// first frame.
    pub fn decode(file: &[u8], options: &Options) -> Result<Self, Box<dyn Error>> {
        let mut decoder = ImageReader::new(Cursor::new(file))
            .with_guessed_format()?
            .into_decoder()?;
        // Files with unreadable metadata can still be shown.
        let profile = decoder.icc_profile().ok().flatten();
        let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(orientation);
        Self::convert(image, profile.as_deref(), options)
    }

    /// Converts pixels in the sRGB color space.
    pub fn from_pixels(pixels: RgbaImage, options: &Options) -> Result<Self, Box<dyn Error>> {
        Self::convert(pixels.into(), None, options)
    }

    fn convert(
        image: DynamicImage,
        profile: Option<&[u8]>,
        options: &Options,
    ) -> Result<Self, Box<dyn Error>> {
        if image.width() == 0 || image.height() == 0 {
            return Err("the image is empty".into());
        }
        let mut light = to_light(image, profile)?;
        light = match options.rotation {
            Rotation::None => light,
            Rotation::Degrees90 => imageops::rotate90(&light),
            Rotation::Degrees180 => imageops::rotate180(&light),
            Rotation::Degrees270 => imageops::rotate270(&light),
        };
        let light = resize(&light, options.fit);

        let shades = options.colors.shades();
        let targets = Targets::from_fn(WIDTH, HEIGHT, |x, y| {
            let value = lightness(f64::from(light.get_pixel(x, y).0[0])) * 2.55;
            Luma([dither::reflectance(value, shades) as f32])
        });
        Ok(Self {
            colors: options.colors,
            preview: dither::quantize(&targets, shades, options.dither),
        })
    }

    pub fn colors(&self) -> Colors {
        self.colors
    }

    /// What the panel will show, with the values 0, 85, 170 and 255.
    pub fn preview(&self) -> &GrayImage {
        &self.preview
    }

    /// The pixels in the format of the driver, with 1 bit each for black/white
    /// and 2 bits for four grays.
    pub fn packed(&self) -> Vec<u8> {
        dither::pack(&self.preview, self.colors.bits_per_pixel())
    }
}

/// Perceived lightness (CIE L*), from 0 to 100.
fn lightness(light: f64) -> f64 {
    let light = light.clamp(0.0, 1.0);
    if light > 216.0 / 24389.0 {
        116.0 * light.cbrt() - 16.0
    } else {
        light * 24389.0 / 27.0
    }
}

/// Converts to grayscale, on a white background if the image is transparent.
fn to_light(image: DynamicImage, profile: Option<&[u8]>) -> Result<Light, Box<dyn Error>> {
    let transform = profile.and_then(|profile| to_srgb(profile, image.color()));
    let bytes_per_channel = image.color().bytes_per_pixel() / image.color().channel_count();
    if bytes_per_channel == 1 {
        rgba_to_light(&image.into_rgba8(), transform.as_deref())
    } else {
        rgba_to_light(&image.into_rgba16(), transform.as_deref())
    }
}

type Transform = dyn TransformExecutor<f32> + Send + Sync;

/// Color conversion for RGBA pixels. `None` for profiles that are broken or don't
/// match the decoded pixels, such as CMYK ones. The image is taken as sRGB then.
fn to_srgb(profile: &[u8], color: ColorType) -> Option<Box<Transform>> {
    let mut profile = ColorProfile::new_from_slice(profile).ok()?;
    match (profile.color_space, color.has_color()) {
        (DataColorSpace::Rgb, true) => {}
        (DataColorSpace::Gray, false) => {
            // The pixels are expanded to RGBA, so use the gray curve for all.
            let curve = profile.gray_trc.take()?;
            profile = ColorProfile::new_srgb();
            profile.red_trc = Some(curve.clone());
            profile.green_trc = Some(curve.clone());
            profile.blue_trc = Some(curve);
            profile.cicp = None;
        }
        _ => return None,
    }
    profile
        .create_transform_f32(
            Layout::Rgba,
            &ColorProfile::new_srgb(),
            Layout::Rgba,
            TransformOptions::default(),
        )
        .ok()
}

fn rgba_to_light<T: Primitive + Into<f32>>(
    image: &ImageBuffer<Rgba<T>, Vec<T>>,
    transform: Option<&Transform>,
) -> Result<Light, Box<dyn Error>>
where
    Rgba<T>: image::Pixel<Subpixel = T>,
{
    let max: f32 = T::DEFAULT_MAX_VALUE.into();
    let mut light = Vec::with_capacity(image.width() as usize * image.height() as usize);
    let mut converted = vec![0.0; image.width() as usize * 4];
    // Row by row, as photos can have many pixels and the Raspberry Pi little memory
    for row in image.rows() {
        let mut pixels: Vec<f32> = row
            .flat_map(|pixel| pixel.0.map(|channel| channel.into() / max))
            .collect();
        if let Some(transform) = transform {
            transform
                .transform(&pixels, &mut converted)
                .map_err(|error| format!("cannot convert the colors: {error}"))?;
            std::mem::swap(&mut pixels, &mut converted);
        }
        light.extend(pixels.as_chunks::<4>().0.iter().map(|pixel| {
            let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(srgb_to_linear);
            let alpha = pixel[3].clamp(0.0, 1.0);
            (0.2126 * r + 0.7152 * g + 0.0722 * b) * alpha + (1.0 - alpha)
        }));
    }
    Light::from_raw(image.width(), image.height(), light).ok_or_else(|| "bad image size".into())
}

fn srgb_to_linear(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn resize(image: &Light, fit: Fit) -> Light {
    let (width, height) = (f64::from(image.width()), f64::from(image.height()));
    let (scale_x, scale_y) = (f64::from(WIDTH) / width, f64::from(HEIGHT) / height);
    let scale = match fit {
        Fit::Stretch => return scaled(image, WIDTH, HEIGHT),
        Fit::Contain => scale_x.min(scale_y),
        Fit::Cover => scale_x.max(scale_y),
    };

    // Crop before scaling, so that extreme proportions don't need huge images.
    let crop = |size: f64, panel: u32| {
        let visible = (f64::from(panel) / scale).round().clamp(1.0, size);
        (((size - visible) / 2.0) as u32, visible as u32)
    };
    let ((left, crop_width), (top, crop_height)) = (crop(width, WIDTH), crop(height, HEIGHT));
    let cropped = imageops::crop_imm(image, left, top, crop_width, crop_height).to_image();

    let target = |size: f64, panel: u32| ((size * scale).round() as u32).clamp(1, panel);
    let content = scaled(&cropped, target(width, WIDTH), target(height, HEIGHT));
    let mut result = Light::from_pixel(WIDTH, HEIGHT, Luma([1.0]));
    let (x, y) = (
        (WIDTH - content.width()) / 2,
        (HEIGHT - content.height()) / 2,
    );
    imageops::replace(&mut result, &content, x.into(), y.into());
    result
}

fn scaled(image: &Light, width: u32, height: u32) -> Light {
    if image.dimensions() == (width, height) {
        return image.clone(); // pixel art and prepared images stay sharp
    }
    imageops::resize(image, width, height, FilterType::Lanczos3)
}
