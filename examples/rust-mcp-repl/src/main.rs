//! A REPL firmware that connects to a local JSON-RPC server, sends each
//! line the user types as an `ask` request, and renders the response with
//! word-wrap + scrollback.
//!
//! Server address: `CARDSIM_MCP_URL` env var, default `127.0.0.1:8765`.
//! Pair with `mcp-mock-server` for end-to-end testing.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::Duration;

use cardputer_hal::{Board, Color};
use cardputer_hal_sim::SimPlatform;
use frontend_native::RunConfig;
use serde_json::{json, Value};

const BG: Color = Color::rgb(0x08, 0x0A, 0x12);
const FG: Color = Color::rgb(0xEC, 0xF0, 0xF8);
const DIM: Color = Color::rgb(0x6A, 0x70, 0x88);
const ACCENT: Color = Color::rgb(0x40, 0xC0, 0x80);
const ERROR: Color = Color::rgb(0xFF, 0x66, 0x66);
const HEADER_BG: Color = Color::rgb(0x16, 0x1C, 0x2A);

const LINE_HEIGHT: i32 = 11;
const TOP: i32 = 18;
const BOTTOM_INPUT_Y: i32 = 122;
const CONTENT_ROWS: usize = ((BOTTOM_INPUT_Y - TOP) / LINE_HEIGHT) as usize;
const COLS: usize = 39;

#[derive(Clone)]
enum LineKind {
    Prompt,
    Reply,
    System,
    Error,
}

#[derive(Clone)]
struct Line {
    kind: LineKind,
    text: String,
}

struct Buffer {
    lines: VecDeque<Line>,
}

impl Buffer {
    fn new() -> Self {
        Self {
            lines: VecDeque::new(),
        }
    }

    fn push(&mut self, kind: LineKind, text: &str) {
        for chunk in wrap(text, COLS) {
            self.lines.push_back(Line {
                kind: kind.clone(),
                text: chunk,
            });
        }
        while self.lines.len() > CONTENT_ROWS {
            self.lines.pop_front();
        }
    }
}

fn wrap(s: &str, cols: usize) -> Vec<String> {
    let mut out = Vec::new();
    for raw_line in s.split('\n') {
        if raw_line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut cur = String::new();
        for word in raw_line.split(' ') {
            if !cur.is_empty() && cur.len() + 1 + word.len() > cols {
                out.push(std::mem::take(&mut cur));
            }
            if word.len() > cols {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                for chunk in word.as_bytes().chunks(cols) {
                    out.push(String::from_utf8_lossy(chunk).into_owned());
                }
                continue;
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out
}

fn main() {
    let cfg = RunConfig {
        board: Board::Adv,
        title: Some("rust-mcp-repl".into()),
        ..Default::default()
    };
    frontend_native::run(cfg, firmware).expect("frontend failed to start");
}

fn firmware(sim: SimPlatform) {
    let d = &sim.display;
    let kb = &sim.keyboard;
    let t = &sim.time;

    d.fill(BG);
    d.fill_rect(0, 0, 240, 14, HEADER_BG);
    d.draw_text(4, 3, "mcp repl  cardputer-adv", FG);

    let url = std::env::var("CARDSIM_MCP_URL").unwrap_or_else(|_| "127.0.0.1:8765".into());
    let buf = Arc::new(Mutex::new(Buffer::new()));
    let next_id = Arc::new(AtomicU64::new(1));
    let status: Arc<Mutex<String>> = Arc::new(Mutex::new(format!("connecting {url}…")));

    let connection = TcpStream::connect_timeout(
        &url.parse()
            .unwrap_or_else(|_| "127.0.0.1:8765".parse().unwrap()),
        Duration::from_secs(2),
    );

    let stream = match connection {
        Ok(s) => {
            *status.lock().unwrap() = format!("connected  {}", url);
            buf.lock().unwrap().push(
                LineKind::System,
                "connected. type a question, enter to send.",
            );
            sim.led.set_rgb(0x10, 0x40, 0x10);
            Some(Arc::new(Mutex::new(s)))
        }
        Err(e) => {
            *status.lock().unwrap() = format!("offline  {e}");
            buf.lock()
                .unwrap()
                .push(LineKind::Error, &format!("could not reach {url}: {e}"));
            buf.lock()
                .unwrap()
                .push(LineKind::System, "start the mock server first:");
            buf.lock()
                .unwrap()
                .push(LineKind::System, "  cargo run -p mcp-mock-server");
            sim.led.set_rgb(0x60, 0x10, 0x10);
            None
        }
    };

    let mut input = String::new();
    let mut cursor_visible = true;
    let mut last_blink = t.millis();
    let mut dirty = true;

    loop {
        let ev = kb.poll();

        for c in &ev.chars {
            if input.chars().count() < COLS - 2 {
                input.push(*c);
                dirty = true;
            }
        }
        if ev.backspace {
            input.pop();
            dirty = true;
        }
        if ev.enter && !input.is_empty() {
            let query = std::mem::take(&mut input);
            buf.lock()
                .unwrap()
                .push(LineKind::Prompt, &format!("> {query}"));
            dirty = true;
            if let Some(s) = &stream {
                let id = next_id.fetch_add(1, Ordering::Relaxed);
                let req = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "method": "ask",
                    "params": {"query": query},
                });
                let s_clone = s.clone();
                let buf_clone = buf.clone();
                let status_clone = status.clone();
                std::thread::spawn(move || {
                    request(&s_clone, &req, &buf_clone, &status_clone);
                });
            } else {
                buf.lock().unwrap().push(
                    LineKind::Error,
                    "no connection — start the mock server and restart.",
                );
            }
        }

        let now = t.millis();
        if now.saturating_sub(last_blink) >= 500 {
            cursor_visible = !cursor_visible;
            last_blink = now;
            dirty = true;
        }

        if dirty {
            render(&sim, &buf, &input, cursor_visible, &status);
            dirty = false;
        }

        t.delay_ms(16);
    }
}

fn request(
    stream: &Arc<Mutex<TcpStream>>,
    req: &Value,
    buf: &Arc<Mutex<Buffer>>,
    status: &Arc<Mutex<String>>,
) {
    let payload = req.to_string();
    let mut s = stream.lock().unwrap();
    if let Err(e) = writeln!(s, "{payload}") {
        buf.lock()
            .unwrap()
            .push(LineKind::Error, &format!("send: {e}"));
        *status.lock().unwrap() = format!("offline  {e}");
        return;
    }
    if let Err(e) = s.flush() {
        buf.lock()
            .unwrap()
            .push(LineKind::Error, &format!("flush: {e}"));
        return;
    }

    let reader_stream = match s.try_clone() {
        Ok(c) => c,
        Err(e) => {
            buf.lock().unwrap().push(LineKind::Error, &format!("{e}"));
            return;
        }
    };
    drop(s);

    let mut reader = BufReader::new(reader_stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        buf.lock().unwrap().push(LineKind::Error, "read failed");
        return;
    }

    let trimmed = line.trim();
    match serde_json::from_str::<Value>(trimmed) {
        Ok(v) => {
            if let Some(err) = v.get("error") {
                buf.lock().unwrap().push(LineKind::Error, &format!("{err}"));
            } else if let Some(result) = v.get("result") {
                let text = result
                    .get("text")
                    .and_then(|t| t.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| result.to_string());
                buf.lock().unwrap().push(LineKind::Reply, &text);
            } else {
                buf.lock()
                    .unwrap()
                    .push(LineKind::Error, "unexpected response shape");
            }
        }
        Err(e) => {
            buf.lock()
                .unwrap()
                .push(LineKind::Error, &format!("parse: {e}"));
        }
    }
}

fn render(
    sim: &SimPlatform,
    buf: &Arc<Mutex<Buffer>>,
    input: &str,
    cursor: bool,
    status: &Arc<Mutex<String>>,
) {
    let d = &sim.display;
    // header
    d.fill_rect(0, 0, 240, 14, HEADER_BG);
    d.draw_text(4, 3, "mcp repl  cardputer-adv", FG);
    let st = status.lock().unwrap().clone();
    let st_short = if st.len() > 22 { &st[..22] } else { &st };
    d.draw_text(4 + 23 * 6, 3, st_short, DIM);

    // body
    d.fill_rect(0, TOP, 240, (BOTTOM_INPUT_Y - TOP - 2) as u32, BG);
    let b = buf.lock().unwrap();
    for (i, line) in b.lines.iter().enumerate() {
        let y = TOP + (i as i32) * LINE_HEIGHT;
        let color = match line.kind {
            LineKind::Prompt => ACCENT,
            LineKind::Reply => FG,
            LineKind::System => DIM,
            LineKind::Error => ERROR,
        };
        d.draw_text(4, y, &line.text, color);
    }

    // input row
    d.fill_rect(0, BOTTOM_INPUT_Y - 2, 240, 14, HEADER_BG);
    d.draw_text(4, BOTTOM_INPUT_Y, ">", ACCENT);
    d.draw_text(14, BOTTOM_INPUT_Y, input, FG);
    if cursor {
        let x = 14 + input.chars().count() as i32 * 6;
        d.fill_rect(x, BOTTOM_INPUT_Y, 6, 10, FG);
    }
}
