//! Real ST7789 display driver for the Cardputer.
//!
//! Owns the SPI bus + display object in a `critical_section::Mutex<RefCell<...>>`
//! so the `EspDisplay` zero-sized trait impl can be `Send + Sync` while still
//! talking to the underlying `!Send` peripheral. The lock window is short —
//! one display call — so the interrupt-disable cost is acceptable for v1.

use core::cell::RefCell;

use cardputer_hal::{Color, Display, DISPLAY_HEIGHT, DISPLAY_WIDTH};
use critical_section::Mutex;
use display_interface_spi::SPIInterface;
use embedded_graphics::{
    mono_font::{
        ascii::{FONT_10X20, FONT_6X10},
        MonoTextStyle,
    },
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::{Baseline, Text},
};
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_hal::{
    delay::Delay,
    gpio::{Level, Output},
    spi::master::{Config as SpiConfig, Spi},
    spi::Mode as SpiMode,
    time::RateExtU32,
};
use mipidsi::{
    models::ST7789,
    options::{ColorInversion, Orientation, Rotation},
    Builder, Display as MipiDisplay,
};

use crate::pin_map;

type DisplaySpi = Spi<'static, esp_hal::Blocking>;
type DisplaySpiDevice = ExclusiveDevice<DisplaySpi, Output<'static>, Delay>;
type DisplayInterface = SPIInterface<DisplaySpiDevice, Output<'static>>;
type ConcreteDisplay = MipiDisplay<DisplayInterface, ST7789, Output<'static>>;

static DISPLAY: Mutex<RefCell<Option<ConcreteDisplay>>> = Mutex::new(RefCell::new(None));

/// Initialize the ST7789 display + backlight. Call once from `run_device`
/// before constructing the [`crate::EspPlatform`].
pub fn init(
    spi_peripheral: esp_hal::peripherals::SPI2,
    sclk: esp_hal::gpio::GpioPin<{ pin_map::LCD_SCLK }>,
    mosi: esp_hal::gpio::GpioPin<{ pin_map::LCD_MOSI }>,
    cs: esp_hal::gpio::GpioPin<{ pin_map::LCD_CS }>,
    dc: esp_hal::gpio::GpioPin<{ pin_map::LCD_DC }>,
    rst: esp_hal::gpio::GpioPin<{ pin_map::LCD_RST }>,
    bl: esp_hal::gpio::GpioPin<{ pin_map::LCD_BL }>,
) {
    // Backlight high = on.
    let _backlight = Output::new(bl, Level::High);

    let cs = Output::new(cs, Level::High);
    let dc = Output::new(dc, Level::Low);
    let rst = Output::new(rst, Level::High);

    let spi_config = SpiConfig::default()
        .with_frequency(40u32.MHz())
        .with_mode(SpiMode::_0);

    let spi = Spi::new(spi_peripheral, spi_config)
        .expect("spi init")
        .with_sck(sclk)
        .with_mosi(mosi);

    let spi_device = ExclusiveDevice::new(spi, cs, Delay::new()).expect("spi device");
    let di = SPIInterface::new(spi_device, dc);

    let mut delay = Delay::new();
    let display = Builder::new(ST7789, di)
        .reset_pin(rst)
        .display_size(DISPLAY_HEIGHT as u16, DISPLAY_WIDTH as u16)
        .display_offset(pin_map::LCD_X_OFFSET, pin_map::LCD_Y_OFFSET)
        .invert_colors(ColorInversion::Inverted)
        .orientation(Orientation::new().rotate(Rotation::Deg90))
        .init(&mut delay)
        .expect("display init");

    critical_section::with(|cs| {
        DISPLAY.borrow(cs).replace(Some(display));
    });
}

/// Public zero-sized handle. All methods lock the static and dispatch to the
/// real display driver.
pub struct EspDisplay;

fn to_rgb565(c: Color) -> Rgb565 {
    Rgb565::new(c.r >> 3, c.g >> 2, c.b >> 3)
}

fn with_display<F: FnOnce(&mut ConcreteDisplay)>(f: F) {
    critical_section::with(|cs| {
        if let Some(d) = DISPLAY.borrow(cs).borrow_mut().as_mut() {
            f(d);
        }
    });
}

impl Display for EspDisplay {
    fn width(&self) -> u32 {
        DISPLAY_WIDTH
    }
    fn height(&self) -> u32 {
        DISPLAY_HEIGHT
    }

    fn fill(&self, color: Color) {
        with_display(|d| {
            let _ = d.clear(to_rgb565(color));
        });
    }

    fn fill_rect(&self, x: i32, y: i32, w: u32, h: u32, color: Color) {
        with_display(|d| {
            let style = PrimitiveStyle::with_fill(to_rgb565(color));
            let _ = Rectangle::new(Point::new(x, y), Size::new(w, h))
                .into_styled(style)
                .draw(d);
        });
    }

    fn draw_text(&self, x: i32, y: i32, text: &str, color: Color) {
        with_display(|d| {
            let style = MonoTextStyle::new(&FONT_6X10, to_rgb565(color));
            let _ = Text::with_baseline(text, Point::new(x, y), style, Baseline::Top).draw(d);
        });
    }

    fn draw_text_big(&self, x: i32, y: i32, text: &str, color: Color) {
        with_display(|d| {
            let style = MonoTextStyle::new(&FONT_10X20, to_rgb565(color));
            let _ = Text::with_baseline(text, Point::new(x, y), style, Baseline::Top).draw(d);
        });
    }

    fn flush(&self) {}
}
