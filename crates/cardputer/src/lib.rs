//! `cardputer` — write your app once, run it on the simulator, flash it to the
//! Cardputer.
//!
//! ```no_run
//! use cardputer::prelude::*;
//!
//! #[cfg(feature = "device")]
//! use esp_backtrace as _;
//!
//! #[cfg(feature = "device")]
//! #[esp_hal::main]
//! fn main() -> ! { cardputer::run_device(firmware) }
//!
//! #[cfg(not(feature = "device"))]
//! fn main() -> std::process::ExitCode { cardputer::run(firmware) }
//!
//! fn firmware(p: Platform) {
//!     p.display.fill(Color::BLACK);
//!     p.display.draw_text(40, 50, "Hello!", Color::WHITE);
//!     loop {
//!         let ev = p.keyboard.poll();
//!         if ev.escape { break; }
//!         p.time.delay_ms(16);
//!     }
//! }
//! ```
//!
//! The backend is selected at compile time by Cargo feature:
//! - `sim` (default) — opens a 240×135 window on the host. Build with the
//!   stable Rust toolchain.
//! - `device` — flashes the real Cardputer (ESP32-S3). Build with the
//!   `esp` Rust toolchain (`cargo +esp run --release --features device
//!   --no-default-features --target xtensa-esp32s3-none-elf`). Most peripherals
//!   are stubbed today; see [`cardputer-hal-esp`] for the current status.
//!
//! [`cardputer-hal-esp`]: ../cardputer_hal_esp/index.html

// no_std because the device feature pulls in a no_std backend. Under the sim
// feature, alloc+std types still work — we just opt into std explicitly via
// the sim module rather than by attribute.
#![cfg_attr(not(feature = "sim"), no_std)]

#[cfg(all(feature = "device", feature = "sim"))]
compile_error!(
    "the `sim` and `device` features are mutually exclusive. \
     pick one — sim for `cargo run` on your host, device for flashing."
);

#[cfg(not(any(feature = "sim", feature = "device")))]
compile_error!(
    "no backend selected. enable either `sim` (host window) or `device` (ESP32-S3 flash)."
);

/// Re-exported from the [`cardputer-ui`](https://crates.io/crates/cardputer-ui)
/// crate so apps using the umbrella keep the ergonomic `cardputer::ui::*`
/// import path. Apps that don't need the rest of the umbrella can depend
/// on `cardputer-ui` directly.
pub use cardputer_ui as ui;

pub use cardputer_hal::{
    AudioCodec, Board, BtnA, Cell, Color, Display, Imu, Ir, Jack, KeyEvent, KeyEvents, Keyboard,
    Led, MatrixPos, Mic, OverflowPolicy, Platform, Sd, SdError, Speaker, Time, Wifi,
    DISPLAY_HEIGHT, DISPLAY_WIDTH,
};

/// Common imports for firmware authors.
pub mod prelude {
    pub use crate::{
        AudioCodec, Board, BtnA, Color, Display, Imu, Ir, Jack, KeyEvents, Keyboard, Led, Mic,
        Platform, Sd, Speaker, Time, Wifi,
    };
}

// ─── sim backend ─────────────────────────────────────────────────────────────

#[cfg(feature = "sim")]
pub use sim::{run, run_with, SimRunConfig};

#[cfg(feature = "sim")]
mod sim {
    use std::path::PathBuf;
    use std::process::ExitCode;

    use cardputer_hal::{Board, OverflowPolicy, Platform};
    use cardputer_hal_sim::SimPlatform;
    use frontend_native::RunConfig;

    /// Run `firmware` on the simulator. Parses standard Cardputer-sim CLI flags
    /// from `std::env::args()` and opens a window.
    pub fn run<F>(firmware: F) -> ExitCode
    where
        F: FnOnce(Platform) + Send + 'static,
    {
        let cfg = match parse_args(std::env::args().skip(1)) {
            Ok(cfg) => cfg,
            Err(Exit::Help) => {
                print_help();
                return ExitCode::SUCCESS;
            }
            Err(Exit::Usage(msg)) => {
                eprintln!("{msg}");
                return ExitCode::from(2);
            }
        };
        run_with(cfg, firmware)
    }

    pub fn run_with<F>(cfg: RunConfig, firmware: F) -> ExitCode
    where
        F: FnOnce(Platform) + Send + 'static,
    {
        let bridge = move |sim: SimPlatform| firmware(Platform::from(sim));
        match frontend_native::run(cfg, bridge) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("cardputer: {e}");
                ExitCode::FAILURE
            }
        }
    }

    #[allow(unused_imports)]
    pub use frontend_native::RunConfig as SimRunConfig;

    #[derive(Debug, PartialEq, Eq)]
    pub(crate) enum Exit {
        Help,
        Usage(String),
    }

    /// Parse Cardputer-sim CLI flags from an iterator of arguments (already
    /// skipped past argv[0]). Pure; no I/O — `--help` produces `Err(Help)`
    /// and the caller is responsible for printing usage.
    pub(crate) fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<RunConfig, Exit> {
        let mut cfg = RunConfig::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let (flag, value) = if let Some(eq) = arg.find('=') {
                let (k, v) = arg.split_at(eq);
                (k.to_string(), Some(v[1..].to_string()))
            } else {
                (arg, None)
            };
            fn take<I: Iterator<Item = String>>(label: &str, it: &mut I) -> Result<String, Exit> {
                it.next()
                    .ok_or_else(|| Exit::Usage(format!("{label} requires a value")))
            }
            match flag.as_str() {
                "-h" | "--help" => {
                    return Err(Exit::Help);
                }
                "--board" => {
                    let v = match value {
                        Some(v) => v,
                        None => take("--board", &mut args)?,
                    };
                    cfg.board = parse_board(&v)?;
                }
                "--fifo-overflow" => {
                    let v = match value {
                        Some(v) => v,
                        None => take("--fifo-overflow", &mut args)?,
                    };
                    cfg.overflow_policy = parse_policy(&v)?;
                }
                "--sd-mount" => {
                    let v = match value {
                        Some(v) => v,
                        None => take("--sd-mount", &mut args)?,
                    };
                    cfg.sd_mount = Some(PathBuf::from(v));
                }
                "--script-port" => {
                    let v = match value {
                        Some(v) => v,
                        None => take("--script-port", &mut args)?,
                    };
                    let port: u16 = v
                        .parse()
                        .map_err(|_| Exit::Usage(format!("invalid port: {v}")))?;
                    cfg.script_addr = Some(format!("127.0.0.1:{port}"));
                }
                "--mic" => cfg.mic_enabled = true,
                other => return Err(Exit::Usage(format!("unknown argument: {other}"))),
            }
        }
        if cfg.title.is_none() {
            cfg.title = Some(format!("Cardputer Sim [{}]", cfg.board.short_name()));
        }
        Ok(cfg)
    }

    fn print_help() {
        println!("cardputer — run a Cardputer app on the simulator\n");
        println!("USAGE:");
        println!("    <your-app> [OPTIONS]\n");
        println!("OPTIONS:");
        println!("    --board <cardputer|cardputer-adv>   Board profile (default: cardputer)");
        println!("    --fifo-overflow <drop-oldest|drop-newest>");
        println!("                                        Adv FIFO policy (default: drop-newest)");
        println!("    --sd-mount <dir>                    Host dir backing the virtual SD card");
        println!(
            "    --script-port <port>                Bind scripting socket on 127.0.0.1:<port>"
        );
        println!("    --mic                               Open host microphone for SimMic input");
        println!("    -h, --help                          Print this help");
    }

    fn parse_board(v: &str) -> Result<Board, Exit> {
        match v {
            "cardputer" | "original" => Ok(Board::Original),
            "cardputer-adv" | "adv" => Ok(Board::Adv),
            other => Err(Exit::Usage(format!("unknown board: {other}"))),
        }
    }

    fn parse_policy(v: &str) -> Result<OverflowPolicy, Exit> {
        match v {
            "drop-oldest" | "drop_oldest" => Ok(OverflowPolicy::DropOldest),
            "drop-newest" | "drop_newest" => Ok(OverflowPolicy::DropNewest),
            other => Err(Exit::Usage(format!("unknown fifo policy: {other}"))),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn args(s: &[&str]) -> Vec<String> {
            s.iter().map(|x| x.to_string()).collect()
        }

        #[test]
        fn empty_args_yield_default_config() {
            let cfg = parse_args(args(&[])).unwrap();
            assert_eq!(cfg.board, Board::Original);
            assert!(cfg.sd_mount.is_none());
            assert!(cfg.script_addr.is_none());
            assert!(!cfg.mic_enabled);
            // parse_args fills in a default title derived from the board.
            assert_eq!(cfg.title.as_deref(), Some("Cardputer Sim [cardputer]"));
        }

        #[test]
        fn default_title_reflects_board_choice() {
            let cfg = parse_args(args(&["--board=adv"])).unwrap();
            assert_eq!(cfg.title.as_deref(), Some("Cardputer Sim [cardputer-adv]"));
        }

        #[test]
        fn help_flag_returns_help_variant() {
            // RunConfig doesn't impl PartialEq, so pattern-match on Err.
            assert!(matches!(parse_args(args(&["-h"])), Err(Exit::Help)));
            assert!(matches!(parse_args(args(&["--help"])), Err(Exit::Help)));
        }

        #[test]
        fn board_flag_accepts_both_styles() {
            let cfg = parse_args(args(&["--board", "cardputer-adv"])).unwrap();
            assert_eq!(cfg.board, Board::Adv);

            let cfg = parse_args(args(&["--board=cardputer-adv"])).unwrap();
            assert_eq!(cfg.board, Board::Adv);

            let cfg = parse_args(args(&["--board=adv"])).unwrap();
            assert_eq!(cfg.board, Board::Adv);

            let cfg = parse_args(args(&["--board=original"])).unwrap();
            assert_eq!(cfg.board, Board::Original);
        }

        #[test]
        fn unknown_board_value_is_usage_error() {
            let err = parse_args(args(&["--board=xyz"])).unwrap_err();
            assert!(matches!(err, Exit::Usage(_)));
        }

        #[test]
        fn missing_value_is_usage_error() {
            let err = parse_args(args(&["--board"])).unwrap_err();
            assert!(matches!(err, Exit::Usage(ref m) if m.contains("requires a value")));
        }

        #[test]
        fn sd_mount_populates_pathbuf() {
            let cfg = parse_args(args(&["--sd-mount=/tmp/cardsim-sd"])).unwrap();
            assert_eq!(
                cfg.sd_mount.as_deref().unwrap(),
                std::path::Path::new("/tmp/cardsim-sd")
            );
        }

        #[test]
        fn script_port_builds_loopback_address() {
            let cfg = parse_args(args(&["--script-port=9123"])).unwrap();
            assert_eq!(cfg.script_addr.as_deref(), Some("127.0.0.1:9123"));
        }

        #[test]
        fn invalid_script_port_is_usage_error() {
            let err = parse_args(args(&["--script-port=notaport"])).unwrap_err();
            assert!(matches!(err, Exit::Usage(ref m) if m.contains("invalid port")));
        }

        #[test]
        fn fifo_overflow_policies_parse() {
            let cfg = parse_args(args(&["--fifo-overflow=drop-oldest"])).unwrap();
            assert_eq!(cfg.overflow_policy, OverflowPolicy::DropOldest);

            let cfg = parse_args(args(&["--fifo-overflow=drop-newest"])).unwrap();
            assert_eq!(cfg.overflow_policy, OverflowPolicy::DropNewest);

            // Underscore alias for ergonomics with shells that split hyphens awkwardly.
            let cfg = parse_args(args(&["--fifo-overflow=drop_oldest"])).unwrap();
            assert_eq!(cfg.overflow_policy, OverflowPolicy::DropOldest);
        }

        #[test]
        fn mic_flag_is_a_bare_toggle() {
            let cfg = parse_args(args(&["--mic"])).unwrap();
            assert!(cfg.mic_enabled);
        }

        #[test]
        fn unknown_flag_is_usage_error() {
            let err = parse_args(args(&["--definitely-not-a-flag"])).unwrap_err();
            assert!(matches!(err, Exit::Usage(ref m) if m.contains("unknown argument")));
        }

        #[test]
        fn combined_flags_compose() {
            let cfg = parse_args(args(&[
                "--board=cardputer-adv",
                "--sd-mount=/tmp/sd",
                "--script-port=9123",
                "--mic",
            ]))
            .unwrap();
            assert_eq!(cfg.board, Board::Adv);
            assert_eq!(
                cfg.sd_mount.as_deref().unwrap(),
                std::path::Path::new("/tmp/sd")
            );
            assert_eq!(cfg.script_addr.as_deref(), Some("127.0.0.1:9123"));
            assert!(cfg.mic_enabled);
        }
    }
}

// ─── device backend ──────────────────────────────────────────────────────────

#[cfg(feature = "device")]
pub use cardputer_hal_esp::run as run_device;

#[cfg(feature = "device")]
pub use cardputer_hal_esp::main;

// The cardputer crate intentionally does NOT provide a magic
// `cardputer::app!` macro for choosing the entry point. esp-hal's `#[main]`
// proc-macro emits absolute `::esp_hal::...` paths in its expansion, which
// only resolve if the user's crate has `esp_hal` as a direct dep. A wrapper
// macro on our side can't hide that. The canonical user-side pattern is
// therefore two cfg blocks; see `examples/rust-app-quickstart/src/main.rs`.
//
// A future `cardputer-macros` proc-macro crate could paper over this by
// emitting paths through its own re-exports — tracked as roadmap polish.
