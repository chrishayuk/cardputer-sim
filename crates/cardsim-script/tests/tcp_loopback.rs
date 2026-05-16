//! End-to-end loopback test for the scripting socket.
//!
//! Spawns `start("127.0.0.1:0", …)` to claim an ephemeral port, then connects
//! a real TcpStream and round-trips line-delimited JSON commands. Catches
//! regressions in framing / buffering / response writing that the in-crate
//! `handle_line` unit tests can't reach.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cardputer_hal::Board;
use cardsim_core::{BoardState, SharedBoard};

fn connect_with_retry(addr: &std::net::SocketAddr) -> TcpStream {
    // The listener thread might not be accepting yet when start() returns
    // (it spawns the accept loop after binding). A short retry loop covers
    // the race without flaking on slow CI.
    for _ in 0..50 {
        if let Ok(s) = TcpStream::connect(addr) {
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            return s;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("could not connect to {addr} after 500ms");
}

fn exchange(
    stream: &mut TcpStream,
    reader: &mut BufReader<TcpStream>,
    command: &str,
) -> serde_json::Value {
    stream.write_all(command.as_bytes()).unwrap();
    stream.write_all(b"\n").unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    serde_json::from_str(line.trim()).unwrap()
}

#[test]
fn round_trip_multiple_commands_over_one_connection() {
    let board: SharedBoard = Arc::new(Mutex::new(BoardState::new(Board::Adv)));
    let addr = cardsim_script::start("127.0.0.1:0", board.clone()).expect("start failed");

    let mut writer = connect_with_retry(&addr);
    let reader_stream = writer.try_clone().unwrap();
    let mut reader = BufReader::new(reader_stream);

    // Ping.
    let resp = exchange(&mut writer, &mut reader, r#"{"cmd":"ping"}"#);
    assert_eq!(resp["ok"], true);

    // Set the headphone jack via the socket, observe board state change.
    let resp = exchange(
        &mut writer,
        &mut reader,
        r#"{"cmd":"jack.set","inserted":true}"#,
    );
    assert_eq!(resp["ok"], true);
    assert!(board.lock().unwrap().headphone_jack.inserted);

    // Push some text, drain it on the board side.
    let resp = exchange(
        &mut writer,
        &mut reader,
        r#"{"cmd":"key.type","text":"abc"}"#,
    );
    assert_eq!(resp["ok"], true);
    let drained = board.lock().unwrap().drain_key_events();
    assert_eq!(drained.chars, vec!['a', 'b', 'c']);

    // imu.get returns the seeded default for an Adv board.
    let resp = exchange(&mut writer, &mut reader, r#"{"cmd":"imu.get"}"#);
    assert_eq!(resp["ok"], true);
    assert!(resp["data"]["accel"].is_array());
}

#[test]
fn malformed_input_yields_error_response_without_dropping_connection() {
    let board: SharedBoard = Arc::new(Mutex::new(BoardState::new(Board::Original)));
    let addr = cardsim_script::start("127.0.0.1:0", board.clone()).expect("start failed");

    let mut writer = connect_with_retry(&addr);
    let reader_stream = writer.try_clone().unwrap();
    let mut reader = BufReader::new(reader_stream);

    // First line: garbage.
    let resp = exchange(&mut writer, &mut reader, "not json {{{");
    assert_eq!(resp["ok"], false);
    assert!(resp["error"].as_str().unwrap().starts_with("parse:"));

    // Connection should still be alive — send a valid command after.
    let resp = exchange(&mut writer, &mut reader, r#"{"cmd":"ping"}"#);
    assert_eq!(resp["ok"], true);
}

#[test]
fn empty_lines_are_skipped() {
    let board: SharedBoard = Arc::new(Mutex::new(BoardState::new(Board::Original)));
    let addr = cardsim_script::start("127.0.0.1:0", board.clone()).expect("start failed");

    let mut writer = connect_with_retry(&addr);
    let reader_stream = writer.try_clone().unwrap();
    let mut reader = BufReader::new(reader_stream);

    // Send a blank line followed by a ping; we should get exactly one response.
    writer.write_all(b"\n").unwrap();
    let resp = exchange(&mut writer, &mut reader, r#"{"cmd":"ping"}"#);
    assert_eq!(resp["ok"], true);
}
