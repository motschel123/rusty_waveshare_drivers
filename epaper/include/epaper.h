/* Copyright (C) 2026 Marcel Schöckel
 * SPDX-License-Identifier: GPL-3.0-or-later */

/* Shows any image on the 13.3inch e-Paper HAT (K).
 *
 * Build the library with `cargo build --release -p epaper`, and link with
 * `-Ltarget/release -lepaper`.
 *
 * Functions that return an int return 0, or -1 if they fail. Those that return a
 * pointer return NULL if they fail. epaper_last_error() has the reason.
 */
#ifndef EPAPER_H
#define EPAPER_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define EPAPER_WIDTH 960
#define EPAPER_HEIGHT 680

enum { EPAPER_GRAY4 = 0, EPAPER_BLACK_WHITE = 1 };
enum {
    EPAPER_CONTAIN = 0, /* show all of the image, with white borders */
    EPAPER_COVER = 1,   /* fill the panel and crop the image */
    EPAPER_STRETCH = 2  /* fill the panel and distort the image */
};

/* Zero is the default for each field. */
typedef struct {
    int32_t colors;    /* EPAPER_GRAY4 or EPAPER_BLACK_WHITE */
    int32_t fit;       /* EPAPER_CONTAIN, EPAPER_COVER or EPAPER_STRETCH */
    int32_t rotation;  /* clockwise: 0, 90, 180 or 270 */
    int32_t no_dither; /* 1 to use the nearest shade for each pixel */
} epaper_options;

/* An image that is ready for the panel. */
typedef struct epaper_picture epaper_picture;

/* Convert a BMP, GIF, JPEG, PNG, PNM, TIFF or WebP file of any size and color
 * space. Free the result with epaper_picture_free(). options can be NULL. */
epaper_picture *epaper_picture_open(const char *path, const epaper_options *options);

/* The same for a file in memory. */
epaper_picture *epaper_picture_decode(const uint8_t *file, size_t len,
                                      const epaper_options *options);

/* The same for sRGB pixels: width * height * 4 bytes, in the order R, G, B, A. */
epaper_picture *epaper_picture_from_pixels(const uint8_t *rgba, uint32_t width, uint32_t height,
                                           const epaper_options *options);

/* Copy what the panel will show, one byte per pixel from 0 (black) to 255. len
 * must be EPAPER_WIDTH * EPAPER_HEIGHT. */
int epaper_picture_preview(const epaper_picture *picture, uint8_t *gray, size_t len);

void epaper_picture_free(epaper_picture *picture);

/* Show a picture. Takes about 10 seconds, and leaves the panel without power,
 * which keeps the picture. Wait at least 180 seconds between two calls, to protect
 * the panel. */
int epaper_show(const epaper_picture *picture);

/* Turn the panel white, for example to store it. */
int epaper_clear(void);

/* The error of the last call that failed in this thread. Valid until the next
 * failure. */
const char *epaper_last_error(void);

#ifdef __cplusplus
}
#endif

#endif
