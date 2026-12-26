"""Run with `python3 epaper/python/test_epaper.py`, after building the library.

Doesn't use the panel. Pillow is optional.
"""

import sys
import tempfile
import unittest
from pathlib import Path

import epaper

try:
    from PIL import Image
except ImportError:
    Image = None

SIZE = epaper.WIDTH * epaper.HEIGHT


def gray_image(value):
    """A PNM file with a single pixel."""
    return b"P5 1 1 255\n" + bytes([value])


class PreviewTest(unittest.TestCase):
    def test_bytes(self):
        self.assertEqual(epaper.preview(gray_image(0), fit="cover"), bytes(SIZE))

    def test_file(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "bläck.pgm"
            path.write_bytes(gray_image(0))
            self.assertEqual(epaper.preview(path, fit="cover"), bytes(SIZE))
            self.assertEqual(epaper.preview(str(path), fit="cover"), bytes(SIZE))

    def test_options(self):
        image = gray_image(110)
        self.assertEqual(set(epaper.preview(image, fit="cover")), {85, 170})
        self.assertEqual(set(epaper.preview(image, colors="bw")), {0, 255})
        self.assertEqual(len(set(epaper.preview(image, fit="cover", dither=False))), 1)
        borders = epaper.preview(gray_image(0))
        self.assertEqual((borders[0], borders[epaper.WIDTH // 2]), (255, 0))

    def test_errors(self):
        with self.assertRaisesRegex(epaper.EpaperError, "/missing.png"):
            epaper.preview("/missing.png")
        with self.assertRaises(epaper.EpaperError):
            epaper.preview(b"not an image")
        for options in ({"colors": "red"}, {"fit": "x"}, {"rotate": 45}):
            with self.assertRaises(ValueError):
                epaper.preview(gray_image(0), **options)

    @unittest.skipIf(sys.platform == "linux", "would use the panel")
    def test_panel_error(self):
        with self.assertRaisesRegex(epaper.EpaperError, "Raspberry Pi"):
            epaper.Panel()

    @unittest.skipIf(Image is None, "needs Pillow")
    def test_pillow(self):
        for mode in ("1", "L", "LA", "P", "RGB", "RGBA", "CMYK", "YCbCr", "HSV", "I;16", "F"):
            with self.subTest(mode=mode):
                black = Image.new("L", (30, 20), 0).convert("RGB")
                if mode in ("I;16", "F"):
                    black = black.convert("L")
                image = black.convert(mode)
                self.assertEqual(epaper.preview(image, fit="cover"), bytes(SIZE))


if __name__ == "__main__":
    unittest.main()
