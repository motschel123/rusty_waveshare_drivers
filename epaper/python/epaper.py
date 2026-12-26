# Copyright (C) 2026 Marcel Schöckel
# SPDX-License-Identifier: GPL-3.0-or-later

"""Shows any image on the 13.3inch e-Paper HAT (K).

    import epaper
    epaper.show("photo.jpg")

Build the library first, with `cargo build --release -p epaper`. This module needs
no other Python packages.
"""

import ctypes
import io
import os
import sys
import threading
from pathlib import Path

WIDTH = 960
HEIGHT = 680

_COLORS = {"gray4": 0, "bw": 1}
_FITS = {"contain": 0, "cover": 1, "stretch": 2}


class EpaperError(Exception):
    """The image can't be converted, or the panel doesn't respond."""


def show(image, *, colors="gray4", fit="contain", rotate=0, dither=True):
    """Show an image on the panel. Takes about 10 seconds.

    image: a file path, the bytes of an image file, or a Pillow image
    colors: "gray4", or "bw" for black and white
    fit: "contain" adds white borders, "cover" crops, "stretch" distorts
    rotate: clockwise, 0, 90, 180 or 270
    dither: False uses the nearest shade for each pixel

    Wait at least 180 seconds between two calls, to protect the panel.
    """
    with _Picture(image, colors, fit, rotate, dither) as picture:
        _check(_lib.epaper_show(picture))


def preview(image, *, colors="gray4", fit="contain", rotate=0, dither=True):
    """Return what show() would display: WIDTH * HEIGHT bytes, from 0 (black) to 255.

    Works on any computer. With Pillow, `Image.frombytes("L", (WIDTH, HEIGHT), data)`
    turns this into an image.
    """
    buffer = (ctypes.c_uint8 * (WIDTH * HEIGHT))()
    with _Picture(image, colors, fit, rotate, dither) as picture:
        _check(_lib.epaper_picture_preview(picture, buffer, len(buffer)))
    return bytes(buffer)


def clear():
    """Turn the panel white, for example to store it."""
    _check(_lib.epaper_clear())


class Panel:
    """The panel, for several pictures in a row with partial refreshes.

        with epaper.Panel() as panel:
            panel.update("first.png")
            panel.update("second.png")

    The panel stays under power until the end of the `with` block. Don't call
    epaper.show() or epaper.clear() inside of it.
    """

    def __init__(self):
        self._lock = threading.Lock()
        self._pointer = _lib.epaper_panel_open()
        if not self._pointer:
            raise _last_error()

    def show(self, image, *, colors="gray4", fit="contain", rotate=0, dither=True):
        """Show an image with a full refresh, like epaper.show().

        Do this now and then, as it removes the traces of partial refreshes.
        """
        self._draw(_lib.epaper_panel_show, image, colors, fit, rotate, dither)

    def update(self, image, *, fit="contain", rotate=0, dither=True):
        """Show an image in black and white with a partial refresh.

        This is fast, doesn't flicker, and only refreshes what changed. Always pass
        the whole image. The first one, or one after grays, gets a full refresh.
        """
        self._draw(_lib.epaper_panel_update, image, "bw", fit, rotate, dither)

    def close(self):
        """Switch the panel off. It keeps the image."""
        with self._lock:
            pointer, self._pointer = self._pointer, None
            _check(_lib.epaper_panel_close(pointer))

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def _draw(self, function, image, colors, fit, rotate, dither):
        with _Picture(image, colors, fit, rotate, dither) as picture, self._lock:
            if not self._pointer:
                raise EpaperError("the panel is closed")
            _check(function(self._pointer, picture))


class _Options(ctypes.Structure):
    _fields_ = [
        ("colors", ctypes.c_int32),
        ("fit", ctypes.c_int32),
        ("rotation", ctypes.c_int32),
        ("no_dither", ctypes.c_int32),
    ]


class _Picture:
    """A converted image that is freed at the end of a `with` block."""

    def __init__(self, image, colors, fit, rotate, dither):
        if colors not in _COLORS:
            raise ValueError(f"colors must be one of {list(_COLORS)}")
        if fit not in _FITS:
            raise ValueError(f"fit must be one of {list(_FITS)}")
        if rotate not in (0, 90, 180, 270):
            raise ValueError("rotate must be 0, 90, 180 or 270")
        options = _Options(_COLORS[colors], _FITS[fit], rotate, not dither)

        if hasattr(image, "save") and hasattr(image, "convert"):
            image = _pillow_to_png(image)
        if isinstance(image, (bytes, bytearray, memoryview)):
            image = bytes(image)
            self._pointer = _lib.epaper_picture_decode(image, len(image), options)
        else:
            self._pointer = _lib.epaper_picture_open(os.fsencode(image), options)
        if not self._pointer:
            raise _last_error()

    def __enter__(self):
        return self._pointer

    def __exit__(self, *_):
        _lib.epaper_picture_free(self._pointer)


def _pillow_to_png(image):
    # PNG keeps the color profile, but doesn't support all of Pillow's modes. The
    # profile of a CMYK image doesn't apply to the converted one.
    profile = image.info.get("icc_profile")
    if image.mode not in ("1", "L", "LA", "P", "RGB", "RGBA", "I;16"):
        if image.mode not in ("RGBX", "RGBa"):
            profile = None
        image = image.convert("RGBA" if image.mode in ("RGBa", "La", "PA") else "RGB")
    buffer = io.BytesIO()
    image.save(buffer, "PNG", compress_level=1, icc_profile=profile)
    return buffer.getvalue()


def _check(status):
    if status != 0:
        raise _last_error()


def _last_error():
    return EpaperError(_lib.epaper_last_error().decode(errors="replace"))


def _load():
    name = "libepaper.dylib" if sys.platform == "darwin" else "libepaper.so"
    built = Path(__file__).resolve().parents[2] / "target" / "release" / name
    path = os.environ.get("EPAPER_LIB", built)
    try:
        lib = ctypes.CDLL(str(path))
    except OSError as error:
        raise ImportError(
            f"Cannot load {path}. Build it with `cargo build --release -p epaper`, "
            f"or set EPAPER_LIB to its location. ({error})"
        ) from error

    options = ctypes.POINTER(_Options)
    for function, result, arguments in [
        ("epaper_picture_open", ctypes.c_void_p, [ctypes.c_char_p, options]),
        ("epaper_picture_decode", ctypes.c_void_p, [ctypes.c_char_p, ctypes.c_size_t, options]),
        (
            "epaper_picture_preview",
            ctypes.c_int,
            [ctypes.c_void_p, ctypes.POINTER(ctypes.c_uint8), ctypes.c_size_t],
        ),
        ("epaper_picture_free", None, [ctypes.c_void_p]),
        ("epaper_show", ctypes.c_int, [ctypes.c_void_p]),
        ("epaper_clear", ctypes.c_int, []),
        ("epaper_panel_open", ctypes.c_void_p, []),
        ("epaper_panel_show", ctypes.c_int, [ctypes.c_void_p, ctypes.c_void_p]),
        ("epaper_panel_update", ctypes.c_int, [ctypes.c_void_p, ctypes.c_void_p]),
        ("epaper_panel_close", ctypes.c_int, [ctypes.c_void_p]),
        ("epaper_last_error", ctypes.c_char_p, []),
    ]:
        getattr(lib, function).restype = result
        getattr(lib, function).argtypes = arguments
    return lib


_lib = _load()
