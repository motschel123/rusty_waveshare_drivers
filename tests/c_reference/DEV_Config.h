// Stand-in for Waveshare's DEV_Config.h. It records the bus traffic of the C
// driver instead of accessing hardware.
#pragma once
#include <stdint.h>

#define UBYTE uint8_t
#define UWORD uint16_t
#define UDOUBLE uint32_t

enum { EPD_RST_PIN, EPD_DC_PIN, EPD_CS_PIN, EPD_BUSY_PIN };

void DEV_Digital_Write(UWORD pin, UBYTE value);
UBYTE DEV_Digital_Read(UWORD pin);
void DEV_SPI_WriteByte(UBYTE value);
void DEV_Delay_ms(UDOUBLE ms);
