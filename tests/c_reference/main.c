// Runs one scenario of the original C driver and prints its bus traffic.
// Keep the scenarios and the trace format in sync with tests/c_parity.rs.
#include "EPD_13in3k.h"
#include <stdio.h>
#include <string.h>

static int dc, busy;

void DEV_Digital_Write(UWORD pin, UBYTE value) {
    if (pin == EPD_DC_PIN) dc = value;
    else if (pin == EPD_RST_PIN) printf("reset %d\n", value);
    else if (pin == EPD_CS_PIN) printf(value ? "\n" : dc ? "data" : "command");
}

// Every wait sees one busy sample, then an idle one.
UBYTE DEV_Digital_Read(UWORD pin) {
    (void)pin;
    busy = !busy;
    printf("busy %d\n", busy);
    return busy;
}

void DEV_SPI_WriteByte(UBYTE value) { printf(" %02x", value); }
void DEV_Delay_ms(UDOUBLE ms) { printf("delay %u\n", ms); }

int main(int argc, char **argv) {
    static UBYTE image[960 * 680 / 4];
    for (UDOUBLE i = 0; i < sizeof image; i++) image[i] = i * 31 + (i >> 8) * 17 + 7;

    const char *scenario = argc > 1 ? argv[1] : "";
    if (!strcmp(scenario, "init")) EPD_13IN3K_Init();
    else if (!strcmp(scenario, "init_partial")) EPD_13IN3K_Init_Part();
    else if (!strcmp(scenario, "init_gray4")) EPD_13IN3K_Init_4GRAY();
    else if (!strcmp(scenario, "clear")) EPD_13IN3K_Clear();
    else if (!strcmp(scenario, "fill_base")) EPD_13IN3K_color_Base(0xA5);
    else if (!strcmp(scenario, "display")) EPD_13IN3K_Display(image);
    else if (!strcmp(scenario, "display_base")) EPD_13IN3K_Display_Base(image);
    else if (!strcmp(scenario, "display_gray4")) EPD_13IN3K_4GrayDisplay(image);
    else if (!strcmp(scenario, "sleep")) EPD_13IN3K_Sleep();
    else if (!strcmp(scenario, "partial_demo")) EPD_13IN3K_Display_Part(image, 10, 150, 200, 50);
    else if (!strcmp(scenario, "partial_full_screen")) EPD_13IN3K_Display_Part(image, 0, 0, 960, 680);
    else if (!strcmp(scenario, "partial_alignments")) {
        for (UWORD x = 500; x < 516; x++)
            for (UWORD w = 1; w <= 24; w++) EPD_13IN3K_Display_Part(image, x, 300, w, 2);
    } else return 1;
    return 0;
}
