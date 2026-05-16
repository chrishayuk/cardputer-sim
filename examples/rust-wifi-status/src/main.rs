//! Cardputer demo: WiFi status panel using the cardputer-ui design system.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

extern crate alloc;

use alloc::format;

use cardputer::prelude::*;
use cardputer::ui::{self, tokens, Size, Variant};

#[cfg(feature = "device")]
use esp_backtrace as _;

#[cfg(feature = "device")]
#[esp_hal::main]
fn main() -> ! {
    cardputer::run_device(firmware)
}

#[cfg(not(feature = "device"))]
fn main() -> std::process::ExitCode {
    cardputer::run(firmware)
}

const SSID: &str = "cardputer-test";

fn firmware(p: Platform) {
    ui::layout(&p, "wifi", Some("esc=quit  enter=reconnect"));
    p.wifi.connect(SSID);

    let mut last_render = 0u64;
    let mut last_connected = false;
    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            p.wifi.disconnect();
            return;
        }
        if ev.enter {
            p.wifi.disconnect();
            p.wifi.connect(SSID);
        }

        let now = p.time.millis();
        if now.saturating_sub(last_render) >= 500 {
            last_render = now;

            let connected = p.wifi.is_connected();
            let ssid = p.wifi.ssid();
            let ip = p.wifi.local_ip();
            let dbm = p.wifi.signal_dbm();

            if connected != last_connected {
                if connected {
                    p.led.set_rgb(0x10, 0x40, 0x10);
                } else {
                    p.led.set_rgb(0x40, 0x10, 0x10);
                }
                last_connected = connected;
            }

            if connected {
                ui::header_pill(&p, "UP", Variant::Success);
            } else {
                ui::header_pill(&p, "...", Variant::Destructive);
            }

            p.display.fill_rect(0, 30, 240, 24, tokens::color::BG);
            let (state, variant) = if connected {
                ("CONNECTED", Variant::Success)
            } else {
                ("connecting", Variant::Destructive)
            };
            ui::text_centered(&p, 32, state, Size::Lg, variant);

            ui::key_value(&p, 62, "target", SSID);
            let ssid_display = if ssid.is_empty() {
                "(none)"
            } else {
                ssid.as_str()
            };
            ui::key_value(&p, 76, "ssid", ssid_display);
            ui::key_value(&p, 90, "ip", &ip);
            let rssi_line = format!("{dbm} dBm");
            ui::key_value(&p, 104, "rssi", &rssi_line);
        }

        p.time.delay_ms(50);
    }
}
