//! WiFi via esp-wifi 0.12 (the release pinned to esp-hal 0.23).
//!
//! What works today:
//! - `init()` brings up the radio: TIMG0 timer, RNG, RADIO_CLK + WIFI peripherals
//!   feed `esp_wifi::init`, then a station-mode `WifiController` is built.
//! - `connect(ssid)` configures the controller for an open network and starts it.
//! - `disconnect()` tears down.
//! - `is_connected()` polls the controller for link state.
//!
//! What's still scaffolded:
//! - `local_ip()` returns "0.0.0.0" — needs a smoltcp / embassy-net stack
//!   on top of `WifiDevice` to get DHCP and a real address. That's the next
//!   focused PR.
//! - `signal_dbm()` returns 0 — the controller doesn't expose RSSI directly
//!   in 0.12; you have to call into the underlying esp-wifi C API.
//! - WPA / password auth — the cardputer-hal `Wifi` trait's `connect(&str)`
//!   signature doesn't currently take a password. A `connect_with_password`
//!   extension is the natural next addition; for now open networks only.

use core::cell::RefCell;

use alloc::string::{String, ToString};

use cardputer_hal::Wifi;
use critical_section::Mutex;
use esp_hal::{
    peripherals::{RADIO_CLK, TIMG0, WIFI},
    rng::Rng,
    timer::timg::TimerGroup,
};
use esp_wifi::{
    init as wifi_init,
    wifi::{
        new_with_config, ClientConfiguration, Configuration, WifiController, WifiDevice,
        WifiStaDevice,
    },
    EspWifiController,
};

struct WifiState {
    // Hold these so they don't drop and tear down the radio. The leading
    // underscores suppress unused-field warnings.
    _ctrl_init: &'static EspWifiController<'static>,
    _device: WifiDevice<'static, WifiStaDevice>,
    controller: WifiController<'static>,
    ssid: String,
}

static WIFI_STATE: Mutex<RefCell<Option<WifiState>>> = Mutex::new(RefCell::new(None));

pub fn init(wifi: WIFI, timg0: TIMG0, rng_peri: esp_hal::peripherals::RNG, radio_clk: RADIO_CLK) {
    let timer = TimerGroup::new(timg0);
    let rng = Rng::new(rng_peri);

    let ctrl_init = wifi_init(timer.timer0, rng, radio_clk).expect("esp-wifi init");
    // Leak the controller-init so its 'static lifetime ties everything together.
    // It's a one-shot per boot, so the leak is fine.
    let ctrl_init: &'static EspWifiController<'static> =
        alloc::boxed::Box::leak(alloc::boxed::Box::new(ctrl_init));

    let (device, controller) =
        new_with_config::<WifiStaDevice>(ctrl_init, wifi, ClientConfiguration::default())
            .expect("wifi new_with_config");

    critical_section::with(|cs| {
        WIFI_STATE.borrow(cs).replace(Some(WifiState {
            _ctrl_init: ctrl_init,
            _device: device,
            controller,
            ssid: String::new(),
        }));
    });
}

pub struct EspWifi;

impl Wifi for EspWifi {
    fn is_connected(&self) -> bool {
        critical_section::with(|cs| {
            WIFI_STATE
                .borrow(cs)
                .borrow()
                .as_ref()
                .map(|s| s.controller.is_connected().unwrap_or(false))
                .unwrap_or(false)
        })
    }

    fn connect(&self, ssid: &str) {
        let mut s = heapless::String::<32>::new();
        let _ = s.push_str(ssid);
        critical_section::with(|cs| {
            if let Some(state) = WIFI_STATE.borrow(cs).borrow_mut().as_mut() {
                let config = Configuration::Client(ClientConfiguration {
                    ssid: s,
                    auth_method: esp_wifi::wifi::AuthMethod::None,
                    ..Default::default()
                });
                let _ = state.controller.set_configuration(&config);
                let _ = state.controller.start();
                let _ = state.controller.connect();
                state.ssid = ssid.to_string();
            }
        });
    }

    fn disconnect(&self) {
        critical_section::with(|cs| {
            if let Some(state) = WIFI_STATE.borrow(cs).borrow_mut().as_mut() {
                let _ = state.controller.disconnect();
                state.ssid.clear();
            }
        });
    }

    fn ssid(&self) -> String {
        critical_section::with(|cs| {
            WIFI_STATE
                .borrow(cs)
                .borrow()
                .as_ref()
                .map(|s| s.ssid.clone())
                .unwrap_or_default()
        })
    }

    fn local_ip(&self) -> String {
        // Until a smoltcp/embassy-net stack is wired on top of WifiDevice
        // we don't have a DHCP-assigned IP to report. Honest stub.
        String::from("0.0.0.0")
    }

    fn signal_dbm(&self) -> i16 {
        // esp-wifi 0.12 doesn't surface RSSI in the safe WifiController API.
        // Pulling it requires calling esp_wifi_sta_get_ap_info via the C API.
        0
    }
}
