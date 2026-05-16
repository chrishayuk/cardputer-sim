//! Minimal line-delimited JSON-RPC 2.0 server with canned replies.
//!
//! Methods:
//! - `ask`  — params `{ "query": "..." }` → result `{ "text": "..." }`
//! - `echo` — params anything → result is the params unchanged
//! - `ping` → result `{ "pong": true }`
//!
//! Bind:
//!   mcp-mock-server [--bind 127.0.0.1:8765]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use serde_json::{json, Value};

const REPLIES: &[&str] = &[
    "Hi! I'm a tiny mock MCP server running on your laptop.\nReplace me with your real chuk-mcp endpoint when you're ready.",
    "Good question. Here's a thought:\nthe answer depends on what you measure, and what you're willing to ignore.",
    "I don't actually know — I only have canned replies.\nBut you can wire me to anything that speaks line-delimited JSON-RPC.",
    "On the Cardputer, every key press is a TCA8418 FIFO event.\nYour code reads it one event at a time.",
    "Two short paragraphs is the house style here.\nIt makes the screen look busy without scrolling forever.",
];

fn main() {
    let mut addr = "127.0.0.1:8765".to_string();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--bind" => {
                if let Some(v) = args.next() {
                    addr = v;
                }
            }
            "-h" | "--help" => {
                eprintln!("mcp-mock-server [--bind <addr:port>]");
                return;
            }
            other => {
                eprintln!("unknown arg: {other}");
                std::process::exit(2);
            }
        }
    }

    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("bind {addr} failed: {e}");
            std::process::exit(1);
        }
    };
    eprintln!("mcp-mock-server listening on {addr}");

    for s in listener.incoming() {
        match s {
            Ok(stream) => {
                thread::spawn(move || handle(stream));
            }
            Err(e) => eprintln!("accept error: {e}"),
        }
    }
}

fn handle(stream: TcpStream) {
    let peer = stream.peer_addr().ok();
    eprintln!("client connected: {peer:?}");
    let writer = match stream.try_clone() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("clone failed: {e}");
            return;
        }
    };
    let reader = BufReader::new(stream);
    let mut writer = writer;
    let mut reply_idx = 0usize;
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("read error: {e}");
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let _ = writeln!(
                    writer,
                    "{}",
                    json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":format!("parse: {e}")}})
                );
                continue;
            }
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or(Value::Null);

        let response = match method {
            "ping" => json!({"jsonrpc":"2.0","id":id,"result":{"pong":true}}),
            "echo" => json!({"jsonrpc":"2.0","id":id,"result":params}),
            "ask" => {
                let reply = REPLIES[reply_idx % REPLIES.len()];
                reply_idx += 1;
                json!({"jsonrpc":"2.0","id":id,"result":{"text": reply}})
            }
            other => {
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":format!("method not found: {other}")}})
            }
        };
        if writeln!(writer, "{response}").is_err() {
            break;
        }
        let _ = writer.flush();
    }
    eprintln!("client gone: {peer:?}");
}
