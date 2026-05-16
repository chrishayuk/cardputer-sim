//! Cardputer GPIO pin assignments, mirrored from the upstream M5Cardputer
//! Arduino library. Original Cardputer (ESP32-S3) only — Adv has a different
//! layout (TCA8418 keyboard controller over I²C) and is not modeled here yet.

// ── Display: ST7789 1.14", 240×135, 16-bit RGB565, SPI ──
pub const LCD_SCLK: u8 = 36;
pub const LCD_MOSI: u8 = 35;
pub const LCD_MISO: u8 = 33; // shared with RST in the M5 schematic; not used for SPI reads
pub const LCD_CS: u8 = 37;
pub const LCD_DC: u8 = 34;
pub const LCD_RST: u8 = 33;
pub const LCD_BL: u8 = 38; // backlight, active high

pub const LCD_WIDTH: u16 = 240;
pub const LCD_HEIGHT: u16 = 135;
// ST7789 240×135 panels need a memory-window offset that varies by batch.
// (52, 40) is what M5Cardputer panels actually want — verified by a first-
// flash test that showed factory firmware bleeding through the rightmost
// 12 px when we used the more-commonly-cited (40, 53).
pub const LCD_X_OFFSET: u16 = 52;
pub const LCD_Y_OFFSET: u16 = 40;

// ── Keyboard matrix (4 rows × 14 cols, via 74HC138 row mux + GPIO cols) ──
// Cardputer drives 3 GPIOs to select one of 4 active rows via a 138 decoder,
// then reads 7 GPIOs for the column states; the matrix is virtually 4×14
// because two physical columns share each electrical column with shift.
pub const KB_ROW_A0: u8 = 8;
pub const KB_ROW_A1: u8 = 9;
pub const KB_ROW_A2: u8 = 11;
pub const KB_COL_PINS: [u8; 7] = [13, 15, 3, 4, 5, 6, 7];

// ── G0 side button ──
pub const BTN_A: u8 = 0;

// ── WS2812 RGB LED ──
pub const LED: u8 = 21;

// ── Speaker (I2S to a small Class D amp) ──
pub const SPK_BCK: u8 = 41;
pub const SPK_LRCK: u8 = 43;
pub const SPK_DOUT: u8 = 42;

// ── Microphone (PDM input on Cardputer) ──
pub const MIC_CLK: u8 = 43;
pub const MIC_DATA: u8 = 46;

// ── IR transmitter ──
pub const IR_TX: u8 = 44;

// ── SD card (shared SPI bus with LCD) ──
pub const SD_CS: u8 = 12;
pub const SD_MISO: u8 = 39;
pub const SD_MOSI: u8 = 14;
pub const SD_SCLK: u8 = 40;
