//! Converts images of many sizes, formats and color spaces.

use std::io::Cursor;

use epaper::{Colors, Fit, HEIGHT, Options, Picture, Rotation, WIDTH};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{
    DynamicImage, GrayImage, ImageBuffer, ImageEncoder, ImageFormat, Luma, Rgb, RgbImage, Rgba,
    RgbaImage,
};
use moxcms::ColorProfile;

fn encode(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    image.write_to(&mut file, format).unwrap();
    file.into_inner()
}

fn png_with_profile(image: &DynamicImage, profile: &ColorProfile) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = PngEncoder::new(&mut file);
    encoder.set_icc_profile(profile.encode().unwrap()).unwrap();
    image.write_with_encoder(encoder).unwrap();
    file
}

fn decode(file: &[u8], options: &Options) -> GrayImage {
    let picture = Picture::decode(file, options).unwrap();
    assert_eq!(picture.preview().dimensions(), (WIDTH, HEIGHT));
    picture.preview().clone()
}

/// Mean pixel value of a rectangle.
fn mean(image: &GrayImage, left: u32, top: u32, width: u32, height: u32) -> f64 {
    let pixels = image::imageops::crop_imm(image, left, top, width, height).to_image();
    let sum: u64 = pixels.iter().map(|&value| u64::from(value)).sum();
    sum as f64 / f64::from(width * height)
}

fn total(image: &GrayImage) -> f64 {
    mean(image, 0, 0, WIDTH, HEIGHT)
}

fn solid(color: [u8; 3]) -> DynamicImage {
    RgbImage::from_pixel(96, 68, Rgb(color)).into()
}

#[test]
fn accepts_any_size() {
    for (width, height) in [
        (1, 1),
        (5000, 3),
        (3, 5000),
        (4000, 3000),
        (960, 680),
        (7, 11),
    ] {
        let black = DynamicImage::from(RgbImage::new(width, height));
        let file = encode(&black, ImageFormat::Png);
        for fit in [Fit::Contain, Fit::Cover, Fit::Stretch] {
            let options = Options {
                fit,
                ..Options::default()
            };
            let result = decode(&file, &options);
            // Something is visible, and only `Contain` leaves white borders.
            assert!(result.contains(&0), "{width}x{height} {fit:?}");
            if fit != Fit::Contain {
                assert_eq!(total(&result), 0.0, "{width}x{height} {fit:?}");
            }
        }
    }
}

#[test]
fn contain_centers_the_image() {
    let file = encode(&RgbImage::new(100, 100).into(), ImageFormat::Png);
    let result = decode(&file, &Options::default());
    let border = (WIDTH - HEIGHT) / 2;
    assert_eq!(mean(&result, 0, 0, border, HEIGHT), 255.0);
    assert_eq!(mean(&result, border, 0, HEIGHT, HEIGHT), 0.0);
    assert_eq!(mean(&result, border + HEIGHT, 0, border, HEIGHT), 255.0);
}

#[test]
fn accepts_all_formats() {
    let image = solid([120, 130, 110]);
    let expected = total(&decode(
        &encode(&image, ImageFormat::Png),
        &Options::default(),
    ));
    for format in [
        ImageFormat::Bmp,
        ImageFormat::Gif,
        ImageFormat::Jpeg,
        ImageFormat::Pnm,
        ImageFormat::Tiff,
        ImageFormat::WebP,
    ] {
        let result = total(&decode(&encode(&image, format), &Options::default()));
        assert!(
            (result - expected).abs() < 3.0,
            "{format:?}: {result}, {expected}"
        );
    }
}

#[test]
fn accepts_all_pixel_types() {
    let gray8: DynamicImage = GrayImage::from_pixel(96, 68, Luma([100])).into();
    let expected = total(&decode(
        &encode(&gray8, ImageFormat::Png),
        &Options::default(),
    ));
    for image in [
        gray8.to_luma_alpha8().into(),
        gray8.to_luma16().into(),
        gray8.to_luma_alpha16().into(),
        gray8.to_rgb8().into(),
        gray8.to_rgba8().into(),
        gray8.to_rgb16().into(),
        DynamicImage::from(gray8.to_rgba16()),
    ] {
        let result = total(&decode(
            &encode(&image, ImageFormat::Png),
            &Options::default(),
        ));
        assert!((result - expected).abs() < 0.5, "{:?}", image.color());
    }
}

#[test]
fn weighs_colors_by_brightness() {
    let brightness = |color| {
        total(&decode(
            &encode(&solid(color), ImageFormat::Png),
            &Options::default(),
        ))
    };
    let (red, green, blue) = (
        brightness([255, 0, 0]),
        brightness([0, 255, 0]),
        brightness([0, 0, 255]),
    );
    assert!(blue < red && red < green, "{red} {green} {blue}");
}

#[test]
fn respects_color_profiles() {
    // The same pixel values stand for different colors.
    let image = solid([60, 200, 60]);
    let srgb = total(&decode(
        &encode(&image, ImageFormat::Png),
        &Options::default(),
    ));
    let tagged = png_with_profile(&image, &ColorProfile::new_srgb());
    assert!((total(&decode(&tagged, &Options::default())) - srgb).abs() < 1.0);

    let gray: DynamicImage = GrayImage::from_pixel(96, 68, Luma([128])).into();
    let plain = total(&decode(
        &encode(&gray, ImageFormat::Png),
        &Options::default(),
    ));
    let linear = png_with_profile(&gray, &ColorProfile::new_gray_with_gamma(1.0));
    let linear = total(&decode(&linear, &Options::default()));
    // Half of the light looks much brighter than the middle of the sRGB scale.
    assert!(linear > plain + 40.0, "{linear} {plain}");
}

#[test]
fn ignores_unusable_profiles() {
    let image = solid([90, 90, 90]);
    let mut file = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut file, 95);
    encoder.set_icc_profile(vec![1, 2, 3]).unwrap();
    image.write_with_encoder(encoder).unwrap();
    decode(&file, &Options::default());

    let gray_profile = ColorProfile::new_gray_with_gamma(2.2);
    decode(
        &png_with_profile(&image, &gray_profile),
        &Options::default(),
    );
}

/// Black at the top, and white below.
fn black_top() -> DynamicImage {
    RgbImage::from_fn(960, 680, |_, y| Rgb([if y < 340 { 0 } else { 255 }; 3])).into()
}

#[test]
fn rotates_clockwise() {
    let file = encode(&black_top(), ImageFormat::Png);
    for (rotation, left, top) in [
        (Rotation::None, 480, 20),
        (Rotation::Degrees90, 900, 340),
        (Rotation::Degrees180, 480, 640),
        (Rotation::Degrees270, 40, 340),
    ] {
        let options = Options {
            rotation,
            fit: Fit::Stretch,
            ..Options::default()
        };
        let result = decode(&file, &options);
        assert_eq!(mean(&result, left, top, 20, 20), 0.0, "{rotation:?}");
        let opposite = mean(&result, WIDTH - left - 20, HEIGHT - top - 20, 20, 20);
        assert_eq!(opposite, 255.0, "{rotation:?}");
    }
}

#[test]
fn respects_the_orientation_of_photos() {
    // An Exif block with orientation 6: rotate 90 degrees clockwise to display
    let mut exif = b"II*\0\x08\0\0\0\x01\0".to_vec();
    exif.extend(b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0");
    let mut file = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut file, 95);
    encoder.set_exif_metadata(exif).unwrap();
    black_top().write_with_encoder(encoder).unwrap();
    let options = Options {
        fit: Fit::Stretch,
        ..Options::default()
    };
    let result = decode(&file, &options);
    assert_eq!(mean(&result, 900, 340, 20, 20), 0.0);
    assert_eq!(mean(&result, 40, 340, 20, 20), 255.0);
}

#[test]
fn puts_transparent_images_on_white() {
    let image = RgbaImage::from_pixel(96, 68, Rgba([0, 0, 0, 0]));
    let result = Picture::from_pixels(image, &Options::default()).unwrap();
    assert_eq!(total(result.preview()), 255.0);
}

#[test]
fn uses_only_the_shades_of_the_mode() {
    let gradient = ImageBuffer::from_fn(960, 680, |x, _| Luma([(x * 255 / 959) as u8]));
    let file = encode(&DynamicImage::from(gradient), ImageFormat::Png);
    for (colors, shades, len) in [
        (Colors::BlackWhite, &[0, 255][..], 81_600),
        (Colors::Gray4, &[0, 85, 170, 255], 163_200),
    ] {
        for dither in [true, false] {
            let options = Options {
                colors,
                dither,
                ..Options::default()
            };
            let picture = Picture::decode(&file, &options).unwrap();
            let mut used: Vec<u8> = picture.preview().iter().copied().collect();
            used.sort_unstable();
            used.dedup();
            assert_eq!(used, shades);
            assert_eq!(picture.packed().len(), len);
        }
    }
}

#[test]
fn keeps_prepared_images() {
    // An image that already uses the panel's size and shades isn't changed.
    let prepared = GrayImage::from_fn(WIDTH, HEIGHT, |x, y| Luma([(x + y) as u8 % 4 * 85]));
    let options = Options {
        dither: false,
        ..Options::default()
    };
    let file = encode(&prepared.clone().into(), ImageFormat::Png);
    assert!(decode(&file, &options) == prepared);
}

#[test]
fn reports_bad_files() {
    for file in [&b""[..], b"not an image", b"\x89PNG\r\n\x1a\n"] {
        assert!(Picture::decode(file, &Options::default()).is_err());
    }
    let error = Picture::open("/missing.png", &Options::default()).unwrap_err();
    assert!(error.to_string().contains("/missing.png"));
}
