//! Functions for other programming languages. `include/epaper.h` describes them.
//!
//! Keep both in sync, as well as `python/epaper.py`.

use std::cell::RefCell;
use std::error::Error;
use std::ffi::{CStr, CString, OsStr, c_char, c_int};
use std::os::unix::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use image::RgbaImage;

use crate::{Colors, Fit, Options, Panel, Picture, Rotation};

/// Plain numbers, as invalid values for a Rust enum would be undefined behavior.
/// Zero is the default for each field.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct EpaperOptions {
    pub colors: i32,
    pub fit: i32,
    pub rotation: i32,
    pub no_dither: i32,
}

impl TryFrom<EpaperOptions> for Options {
    type Error = &'static str;

    fn try_from(options: EpaperOptions) -> Result<Self, Self::Error> {
        Ok(Self {
            colors: match options.colors {
                0 => Colors::Gray4,
                1 => Colors::BlackWhite,
                _ => return Err("unknown value for colors"),
            },
            fit: match options.fit {
                0 => Fit::Contain,
                1 => Fit::Cover,
                2 => Fit::Stretch,
                _ => return Err("unknown value for fit"),
            },
            rotation: match options.rotation {
                0 => Rotation::None,
                90 => Rotation::Degrees90,
                180 => Rotation::Degrees180,
                270 => Rotation::Degrees270,
                _ => return Err("rotation must be 0, 90, 180 or 270"),
            },
            dither: options.no_dither == 0,
        })
    }
}

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::default();
}

/// Runs a function and stores its error. Panics must not reach the caller.
fn catch<T>(function: impl FnOnce() -> Result<T, Box<dyn Error>>) -> Option<T> {
    let message = match catch_unwind(AssertUnwindSafe(function)) {
        Ok(Ok(value)) => return Some(value),
        Ok(Err(error)) => error.to_string(),
        Err(_) => "internal error".to_owned(),
    };
    let message = CString::new(message.replace('\0', " ")).unwrap_or_default();
    LAST_ERROR.set(message);
    None
}

fn status(result: Option<()>) -> c_int {
    if result.is_some() { 0 } else { -1 }
}

fn into_pointer<T>(value: Option<T>) -> *mut T {
    value.map_or(ptr::null_mut(), |value| Box::into_raw(Box::new(value)))
}

/// # Safety
///
/// `options` must be null or point to valid options.
unsafe fn read_options(options: *const EpaperOptions) -> Result<Options, Box<dyn Error>> {
    // SAFETY: Guaranteed by the caller.
    let options = unsafe { options.as_ref() };
    Ok(options.copied().unwrap_or_default().try_into()?)
}

/// # Safety
///
/// `data` must be null or point to `len` readable bytes.
unsafe fn read_bytes<'a>(data: *const u8, len: usize) -> Result<&'a [u8], Box<dyn Error>> {
    if data.is_null() {
        return Err("data is null".into());
    }
    // SAFETY: Not null, and otherwise guaranteed by the caller.
    Ok(unsafe { std::slice::from_raw_parts(data, len) })
}

/// The error of the last call that failed in this thread.
#[unsafe(no_mangle)]
pub extern "C" fn epaper_last_error() -> *const c_char {
    LAST_ERROR.with_borrow(|error| error.as_ptr())
}

/// # Safety
///
/// `path` must be null or a C string, and `options` null or valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epaper_picture_open(
    path: *const c_char,
    options: *const EpaperOptions,
) -> *mut Picture {
    into_pointer(catch(|| {
        if path.is_null() {
            return Err("path is null".into());
        }
        // SAFETY: Not null, and otherwise guaranteed by the caller.
        let (path, options) = unsafe { (CStr::from_ptr(path), read_options(options)?) };
        Picture::open(OsStr::from_bytes(path.to_bytes()), &options)
    }))
}

/// # Safety
///
/// `file` must point to `len` readable bytes, and `options` be null or valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epaper_picture_decode(
    file: *const u8,
    len: usize,
    options: *const EpaperOptions,
) -> *mut Picture {
    into_pointer(catch(|| {
        // SAFETY: Guaranteed by the caller.
        let (file, options) = unsafe { (read_bytes(file, len)?, read_options(options)?) };
        Picture::decode(file, &options)
    }))
}

/// # Safety
///
/// `rgba` must point to `width * height * 4` readable bytes, and `options` be null
/// or valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epaper_picture_from_pixels(
    rgba: *const u8,
    width: u32,
    height: u32,
    options: *const EpaperOptions,
) -> *mut Picture {
    into_pointer(catch(|| {
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|&len| len <= isize::MAX as usize)
            .ok_or("the image is too large")?;
        // SAFETY: Guaranteed by the caller.
        let (pixels, options) = unsafe { (read_bytes(rgba, len)?, read_options(options)?) };
        let pixels = RgbaImage::from_raw(width, height, pixels.to_vec()).ok_or("bad size")?;
        Picture::from_pixels(pixels, &options)
    }))
}

/// # Safety
///
/// `picture` must be null or a picture that wasn't freed, and `gray` point to `len`
/// writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epaper_picture_preview(
    picture: *const Picture,
    gray: *mut u8,
    len: usize,
) -> c_int {
    status(catch(|| {
        // SAFETY: Guaranteed by the caller.
        let picture = unsafe { picture.as_ref() }.ok_or("picture is null")?;
        let pixels = picture.preview().as_raw();
        if gray.is_null() || len != pixels.len() {
            return Err(format!("the buffer must have {} bytes", pixels.len()).into());
        }
        // SAFETY: The caller guarantees `len` writable bytes, which is also the
        // length of the source. A buffer of the caller can't overlap with it.
        unsafe { ptr::copy_nonoverlapping(pixels.as_ptr(), gray, len) };
        Ok(())
    }))
}

/// # Safety
///
/// `picture` must be null or a picture that wasn't freed. It can't be used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epaper_picture_free(picture: *mut Picture) {
    if !picture.is_null() {
        // SAFETY: Created by `into_pointer`, and not freed as the caller guarantees.
        drop(unsafe { Box::from_raw(picture) });
    }
}

/// # Safety
///
/// `picture` must be null or a picture that wasn't freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epaper_show(picture: *const Picture) -> c_int {
    status(catch(|| {
        // SAFETY: Guaranteed by the caller.
        crate::show(unsafe { picture.as_ref() }.ok_or("picture is null")?)
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn epaper_clear() -> c_int {
    status(catch(crate::clear))
}

#[unsafe(no_mangle)]
pub extern "C" fn epaper_panel_open() -> *mut Panel {
    into_pointer(catch(Panel::open))
}

/// # Safety
///
/// `panel` must be null or an open panel that no other thread is using, and
/// `picture` null or a picture that wasn't freed.
unsafe fn with_panel(
    panel: *mut Panel,
    picture: *const Picture,
    draw: impl FnOnce(&mut Panel, &Picture) -> Result<(), Box<dyn Error>>,
) -> c_int {
    status(catch(|| {
        // SAFETY: Guaranteed by the caller.
        let (panel, picture) = unsafe { (panel.as_mut(), picture.as_ref()) };
        draw(
            panel.ok_or("panel is null")?,
            picture.ok_or("picture is null")?,
        )
    }))
}

/// # Safety
///
/// `panel` must be null or an open panel that no other thread is using, and
/// `picture` null or a picture that wasn't freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epaper_panel_show(panel: *mut Panel, picture: *const Picture) -> c_int {
    // SAFETY: Guaranteed by the caller.
    unsafe { with_panel(panel, picture, Panel::show) }
}

/// # Safety
///
/// `panel` must be null or an open panel that no other thread is using, and
/// `picture` null or a picture that wasn't freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epaper_panel_update(panel: *mut Panel, picture: *const Picture) -> c_int {
    // SAFETY: Guaranteed by the caller.
    unsafe { with_panel(panel, picture, Panel::update) }
}

/// # Safety
///
/// `panel` must be null or an open panel that no other thread is using. It can't be
/// used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epaper_panel_close(panel: *mut Panel) -> c_int {
    if panel.is_null() {
        return 0;
    }
    // SAFETY: Created by `into_pointer`, and not closed as the caller guarantees.
    let panel = unsafe { Box::from_raw(panel) };
    status(catch(|| panel.close()))
}
