"""A clock with partial refreshes. Needs no other Python packages.

    python3 epaper/python/clock.py [UPDATES]

Updates the time 30 times by default, at most once a second. A partial refresh takes
about 1.25 seconds on a Raspberry Pi, so some seconds are skipped. For a clock that
runs all day, only show hours and minutes, and do a full refresh with panel.show()
now and then.
"""

import sys
import time

import epaper

# Lit segments: top, top left, top right, middle, bottom left, bottom right, bottom
DIGITS = ["1110111", "0010010", "1011101", "1011011", "0111010",
          "1101011", "1101111", "1010010", "1111111", "1111011"]  # fmt: skip
SEGMENTS = [(0, 0, 100, 16), (0, 0, 16, 100), (84, 0, 16, 100), (0, 92, 100, 16),
            (0, 100, 16, 100), (84, 100, 16, 100), (0, 184, 100, 16)]  # fmt: skip


def draw(text):
    """Return an image file (PNM) with digits and colons."""
    pixels = bytearray(b"\xff" * (epaper.WIDTH * epaper.HEIGHT))

    def fill(left, top, width, height):
        for y in range(top, top + height):
            start = y * epaper.WIDTH + left
            pixels[start : start + width] = bytes(width)

    x = 100
    for character in text:
        if character == ":":
            fill(x, 300, 16, 16)
            fill(x, 380, 16, 16)
            x += 46
            continue
        for lit, (left, top, width, height) in zip(DIGITS[int(character)], SEGMENTS):
            if lit == "1":
                fill(x + left, 240 + top, width, height)
        x += 120
    return b"P5 %d %d 255\n" % (epaper.WIDTH, epaper.HEIGHT) + pixels


def main():
    updates = int(sys.argv[1]) if len(sys.argv) > 1 else 30
    with epaper.Panel() as panel:
        for i in range(updates + 1):
            start = time.monotonic()
            now = time.strftime("%H:%M:%S")
            panel.update(draw(now))  # the first one is a full refresh
            took = time.monotonic() - start
            print(f"{now}: {'full' if i == 0 else 'partial'} refresh, {took:.2f} s")
            time.sleep(max(0, 1 - took))


if __name__ == "__main__":
    main()
