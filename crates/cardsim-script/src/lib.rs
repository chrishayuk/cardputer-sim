//! Line-delimited JSON IPC for scripting the simulator.
//!
//! Spawn a TCP listener with [`start`] and clients can mutate board state
//! by sending one JSON object per line. Each response is also a single
//! JSON line.
//!
//! Implemented commands (M9 subset):
//! - `{"cmd": "imu.set", "accel": [x,y,z], "gyro": [x,y,z]}`
//! - `{"cmd": "imu.get"}` -> `{"accel": [...], "gyro": [...], "temp": f}`
//! - `{"cmd": "jack.set", "inserted": bool}`
//! - `{"cmd": "led.get"}` -> `{"rgb": [r,g,b]}`
//! - `{"cmd": "btn.tap"}` (G0 press + release)
//! - `{"cmd": "key.type", "text": "..."}`
//! - `{"cmd": "battery.set", ...}` — placeholder, returns "unsupported"
//! - `{"cmd": "ping"}` -> `{"ok": true}`

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread;

use cardputer_hal::KeyEvent;
use cardsim_core::SharedBoard;
use serde::{Deserialize, Serialize};

/// Bind the scripting socket on `addr` and spawn its accept loop.
///
/// Returns the actually-bound `SocketAddr`, which differs from `addr` when
/// `addr` uses port 0 (ephemeral) — useful for integration tests that need
/// to discover the OS-assigned port.
pub fn start(addr: &str, board: SharedBoard) -> std::io::Result<SocketAddr> {
    let listener = TcpListener::bind(addr)?;
    let bound = listener.local_addr()?;
    eprintln!("[cardsim] scripting socket listening on {bound}");
    thread::Builder::new()
        .name("cardsim-script-listener".into())
        .spawn(move || accept_loop(listener, board))?;
    Ok(bound)
}

fn accept_loop(listener: TcpListener, board: SharedBoard) {
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let board = board.clone();
                let peer = s.peer_addr().ok();
                if let Err(e) = thread::Builder::new()
                    .name("cardsim-script-client".into())
                    .spawn(move || handle_client(s, board))
                {
                    eprintln!("[cardsim] script: spawn failed for {peer:?}: {e}");
                }
            }
            Err(e) => eprintln!("[cardsim] script: accept error: {e}"),
        }
    }
}

fn handle_client(stream: TcpStream, board: SharedBoard) {
    let peer = stream.peer_addr().ok();
    let writer = match stream.try_clone() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("[cardsim] script: clone failed for {peer:?}: {e}");
            return;
        }
    };
    let reader = BufReader::new(stream);
    let mut writer = writer;
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let resp = handle_line(&line, &board);
        let bytes = serde_json::to_string(&resp)
            .unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"serialize: {e}\"}}"));
        if writer.write_all(bytes.as_bytes()).is_err() {
            break;
        }
        if writer.write_all(b"\n").is_err() {
            break;
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "cmd")]
enum Command {
    #[serde(rename = "ping")]
    Ping,
    #[serde(rename = "imu.set")]
    ImuSet {
        accel: Option<[f32; 3]>,
        gyro: Option<[f32; 3]>,
        temperature: Option<f32>,
    },
    #[serde(rename = "imu.get")]
    ImuGet,
    #[serde(rename = "jack.set")]
    JackSet { inserted: bool },
    #[serde(rename = "led.get")]
    LedGet,
    #[serde(rename = "btn.tap")]
    BtnTap,
    #[serde(rename = "key.type")]
    KeyType { text: String },
    #[serde(rename = "wifi.set")]
    WifiSet {
        connected: Option<bool>,
        ssid: Option<String>,
        ip: Option<String>,
        signal_dbm: Option<i16>,
    },
    #[serde(rename = "wifi.get")]
    WifiGet,
}

#[derive(Serialize)]
struct Response {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
}

impl Response {
    fn ok() -> Self {
        Self {
            ok: true,
            error: None,
            data: None,
        }
    }
    fn ok_data(data: serde_json::Value) -> Self {
        Self {
            ok: true,
            error: None,
            data: Some(data),
        }
    }
    fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            data: None,
        }
    }
}

fn handle_line(line: &str, board: &SharedBoard) -> Response {
    let cmd: Command = match serde_json::from_str(line) {
        Ok(c) => c,
        Err(e) => return Response::err(format!("parse: {e}")),
    };
    match cmd {
        Command::Ping => Response::ok(),
        Command::ImuSet {
            accel,
            gyro,
            temperature,
        } => {
            let mut b = board.lock().unwrap();
            if let Some([x, y, z]) = accel {
                b.imu.accel = (x, y, z);
            }
            if let Some([x, y, z]) = gyro {
                b.imu.gyro = (x, y, z);
            }
            if let Some(t) = temperature {
                b.imu.temperature = t;
            }
            Response::ok()
        }
        Command::ImuGet => {
            let b = board.lock().unwrap();
            let (ax, ay, az) = b.imu.accel;
            let (gx, gy, gz) = b.imu.gyro;
            Response::ok_data(serde_json::json!({
                "accel": [ax, ay, az],
                "gyro": [gx, gy, gz],
                "temperature": b.imu.temperature,
            }))
        }
        Command::JackSet { inserted } => {
            board.lock().unwrap().headphone_jack.inserted = inserted;
            Response::ok()
        }
        Command::LedGet => {
            let l = board.lock().unwrap().led;
            Response::ok_data(serde_json::json!({"rgb": [l.r, l.g, l.b]}))
        }
        Command::BtnTap => {
            let mut b = board.lock().unwrap();
            b.set_g0(true);
            b.set_g0(false);
            Response::ok()
        }
        Command::WifiSet {
            connected,
            ssid,
            ip,
            signal_dbm,
        } => {
            let mut b = board.lock().unwrap();
            if let Some(c) = connected {
                b.wifi.connected = c;
            }
            if let Some(s) = ssid {
                b.wifi.ssid = s;
            }
            if let Some(i) = ip {
                b.wifi.ip = i;
            }
            if let Some(d) = signal_dbm {
                b.wifi.signal_dbm = d;
            }
            Response::ok()
        }
        Command::WifiGet => {
            let b = board.lock().unwrap();
            Response::ok_data(serde_json::json!({
                "connected": b.wifi.connected,
                "ssid": b.wifi.ssid,
                "ip": b.wifi.ip,
                "signal_dbm": b.wifi.signal_dbm,
            }))
        }
        Command::KeyType { text } => {
            let events: Vec<KeyEvent> = text
                .chars()
                .map(|c| match c {
                    '\n' => KeyEvent::Enter,
                    '\t' => KeyEvent::Tab,
                    '\x08' => KeyEvent::Backspace,
                    other => KeyEvent::Char(other),
                })
                .collect();
            board.lock().unwrap().push_key_events(events);
            Response::ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardputer_hal::Board;
    use cardsim_core::BoardState;
    use std::sync::{Arc, Mutex};

    fn make_board() -> SharedBoard {
        Arc::new(Mutex::new(BoardState::new(Board::Adv)))
    }

    /// Serialize response back to a `Value` so tests can match on its shape
    /// without having to make `Response` fields public.
    fn resp_json(r: Response) -> serde_json::Value {
        serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap()
    }

    #[test]
    fn malformed_json_returns_parse_error() {
        let board = make_board();
        let r = resp_json(handle_line("not json {{{", &board));
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().starts_with("parse:"));
    }

    #[test]
    fn unknown_command_returns_parse_error() {
        let board = make_board();
        // Unknown `cmd` tag → serde tagged-enum parse error.
        let r = resp_json(handle_line(r#"{"cmd":"nope"}"#, &board));
        assert_eq!(r["ok"], false);
    }

    #[test]
    fn ping_returns_ok() {
        let board = make_board();
        let r = resp_json(handle_line(r#"{"cmd":"ping"}"#, &board));
        assert_eq!(r["ok"], true);
        assert!(r.get("error").is_none() || r["error"].is_null());
    }

    #[test]
    fn imu_set_updates_state_and_imu_get_returns_it() {
        let board = make_board();
        let r = resp_json(handle_line(
            r#"{"cmd":"imu.set","accel":[0.1,0.2,9.81],"gyro":[1.0,2.0,3.0],"temperature":25.5}"#,
            &board,
        ));
        assert_eq!(r["ok"], true);

        let r = resp_json(handle_line(r#"{"cmd":"imu.get"}"#, &board));
        assert_eq!(r["ok"], true);
        let data = &r["data"];
        assert_eq!(data["accel"][0].as_f64().unwrap(), 0.1f32 as f64);
        assert_eq!(data["accel"][2].as_f64().unwrap(), 9.81f32 as f64);
        assert_eq!(data["gyro"][1].as_f64().unwrap(), 2.0);
        assert_eq!(data["temperature"].as_f64().unwrap(), 25.5f32 as f64);
    }

    #[test]
    fn imu_set_partial_update_preserves_other_fields() {
        let board = make_board();
        // Seed gyro + temp; then update only accel and verify gyro+temp survive.
        handle_line(
            r#"{"cmd":"imu.set","gyro":[1.0,1.0,1.0],"temperature":40.0}"#,
            &board,
        );
        handle_line(r#"{"cmd":"imu.set","accel":[0.0,0.0,1.0]}"#, &board);
        let b = board.lock().unwrap();
        assert_eq!(b.imu.gyro, (1.0, 1.0, 1.0));
        assert_eq!(b.imu.temperature, 40.0);
        assert_eq!(b.imu.accel, (0.0, 0.0, 1.0));
    }

    #[test]
    fn jack_set_toggles_board_state() {
        let board = make_board();
        assert!(!board.lock().unwrap().headphone_jack.inserted);
        let r = resp_json(handle_line(r#"{"cmd":"jack.set","inserted":true}"#, &board));
        assert_eq!(r["ok"], true);
        assert!(board.lock().unwrap().headphone_jack.inserted);
    }

    #[test]
    fn led_get_returns_current_rgb() {
        let board = make_board();
        board.lock().unwrap().led = cardsim_core::LedState {
            r: 10,
            g: 20,
            b: 30,
        };
        let r = resp_json(handle_line(r#"{"cmd":"led.get"}"#, &board));
        assert_eq!(r["data"]["rgb"], serde_json::json!([10, 20, 30]));
    }

    #[test]
    fn btn_tap_produces_press_then_release_edges() {
        let board = make_board();
        // Pre-condition: no edges yet.
        let b0 = board.lock().unwrap().g0_button;
        assert!(!b0.edge_pressed && !b0.edge_released);

        let r = resp_json(handle_line(r#"{"cmd":"btn.tap"}"#, &board));
        assert_eq!(r["ok"], true);

        let b = board.lock().unwrap();
        assert!(b.g0_button.edge_pressed);
        assert!(b.g0_button.edge_released);
        // Tap leaves the button in the released state.
        assert!(!b.g0_button.down);
    }

    #[test]
    fn key_type_translates_special_chars() {
        let board = make_board();
        // `` is JSON's escape for ASCII backspace (0x08); the handler
        // maps it to KeyEvent::Backspace alongside \n→Enter and \t→Tab.
        let r = resp_json(handle_line(
            "{\"cmd\":\"key.type\",\"text\":\"hi\\n\\t\\u0008x\"}",
            &board,
        ));
        assert_eq!(r["ok"], true);
        let events = board.lock().unwrap().drain_key_events();
        assert_eq!(events.chars, vec!['h', 'i', 'x']);
        assert!(events.enter);
        assert!(events.tab);
        assert!(events.backspace);
    }

    #[test]
    fn wifi_set_partial_then_get_returns_all_fields() {
        let board = make_board();
        handle_line(
            r#"{"cmd":"wifi.set","connected":true,"ssid":"home","ip":"10.0.0.5","signal_dbm":-42}"#,
            &board,
        );
        let r = resp_json(handle_line(r#"{"cmd":"wifi.get"}"#, &board));
        let data = &r["data"];
        assert_eq!(data["connected"], true);
        assert_eq!(data["ssid"], "home");
        assert_eq!(data["ip"], "10.0.0.5");
        assert_eq!(data["signal_dbm"], -42);

        // A partial wifi.set leaves the unspecified fields alone.
        handle_line(r#"{"cmd":"wifi.set","connected":false}"#, &board);
        let r = resp_json(handle_line(r#"{"cmd":"wifi.get"}"#, &board));
        assert_eq!(r["data"]["connected"], false);
        assert_eq!(r["data"]["ssid"], "home");
    }
}
