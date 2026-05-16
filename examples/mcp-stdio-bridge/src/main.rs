//! Adapter that fronts an MCP stdio server with the cardsim line-delimited
//! JSON-RPC protocol on TCP, so `rust-mcp-repl` can talk to real servers
//! (e.g. `chuk-mcp-server`, `mcp-server-everything`) instead of the mock.
//!
//! Usage:
//!   mcp-stdio-bridge \
//!       --bind 127.0.0.1:8765 \
//!       --tool ask \
//!       --command "python -m chuk_mcp_server"
//!
//! On the cardsim side: `CARDSIM_MCP_URL=127.0.0.1:8765 cargo run -p rust-mcp-repl`.
//!
//! Protocol translation:
//! - REPL → bridge: `{"method":"ask","params":{"query":"…"}}`
//! - bridge → child: MCP `initialize` (once), then `tools/call` with
//!   `name=<--tool>` and `arguments={"query":"…"}` (overridable via `--arg-key`)
//! - child → bridge: MCP response; the first text content block is extracted
//! - bridge → REPL: `{"id":<n>,"jsonrpc":"2.0","result":{"text":"…"}}`
//!
//! MCP stdio transport is newline-delimited JSON-RPC, same framing we use
//! on the TCP side — that keeps the bridge simple.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{json, Value};

struct Args {
    bind: String,
    command: String,
    tool: String,
    arg_key: String,
    protocol_version: String,
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut bind = "127.0.0.1:8765".to_string();
        let mut command: Option<String> = None;
        let mut tool = "ask".to_string();
        let mut arg_key = "query".to_string();
        let mut protocol_version = "2024-11-05".to_string();
        let mut it = std::env::args().skip(1);
        while let Some(a) = it.next() {
            match a.as_str() {
                "--bind" => bind = it.next().ok_or("--bind requires a value")?.to_string(),
                "--command" => {
                    command = Some(it.next().ok_or("--command requires a value")?.to_string())
                }
                "--tool" => tool = it.next().ok_or("--tool requires a value")?.to_string(),
                "--arg-key" => arg_key = it.next().ok_or("--arg-key requires a value")?.to_string(),
                "--protocol-version" => {
                    protocol_version = it
                        .next()
                        .ok_or("--protocol-version requires a value")?
                        .to_string()
                }
                "-h" | "--help" => {
                    eprintln!(
                        "mcp-stdio-bridge [--bind addr:port] --command <cmd> [--tool <name>] [--arg-key <k>] [--protocol-version <v>]"
                    );
                    std::process::exit(0);
                }
                other => return Err(format!("unknown arg: {other}")),
            }
        }
        let command = command.ok_or("--command is required")?;
        Ok(Self {
            bind,
            command,
            tool,
            arg_key,
            protocol_version,
        })
    }
}

struct McpChild {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: AtomicU64,
}

impl McpChild {
    fn spawn(command: &str) -> std::io::Result<Self> {
        let mut parts = shell_split(command);
        if parts.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "empty --command",
            ));
        }
        let prog = parts.remove(0);
        let mut child = Command::new(prog)
            .args(parts)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdin = child.stdin.take().expect("stdin piped");
        let stdout = BufReader::new(child.stdout.take().expect("stdout piped"));
        Ok(Self {
            child,
            stdin,
            stdout,
            next_id: AtomicU64::new(1),
        })
    }

    fn send(&mut self, msg: &Value) -> std::io::Result<()> {
        let s = msg.to_string();
        self.stdin.write_all(s.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()
    }

    /// Read the next message with the given id (skipping notifications/other ids).
    fn recv_id(&mut self, id: u64) -> std::io::Result<Value> {
        loop {
            let mut line = String::new();
            let n = self.stdout.read_line(&mut line)?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "child closed stdout",
                ));
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(trimmed).map_err(io_other)?;
            if let Some(rid) = v.get("id").and_then(|i| i.as_u64()) {
                if rid == id {
                    return Ok(v);
                }
            }
            // Otherwise it's a notification or unrelated reply — drop it.
        }
    }

    fn request(&mut self, method: &str, params: Value) -> std::io::Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let msg = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.send(&msg)?;
        self.recv_id(id)
    }

    fn notify(&mut self, method: &str, params: Value) -> std::io::Result<()> {
        let msg = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        self.send(&msg)
    }
}

impl Drop for McpChild {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn shell_split(s: &str) -> Vec<String> {
    // Tiny POSIX-ish splitter: spaces separate, single/double quotes group.
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '\'') | (None, '"') => quote = Some(c),
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            (_, c) => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn io_other<E: std::error::Error + Send + Sync + 'static>(e: E) -> std::io::Error {
    std::io::Error::other(e)
}

fn main() -> std::io::Result<()> {
    let args = Args::parse().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });

    eprintln!(
        "[bridge] spawning child: {} (tool={}, arg-key={})",
        args.command, args.tool, args.arg_key
    );
    let mut child = McpChild::spawn(&args.command)?;

    let init_resp = child.request(
        "initialize",
        json!({
            "protocolVersion": args.protocol_version,
            "capabilities": {},
            "clientInfo": {
                "name": "cardsim-bridge",
                "version": env!("CARGO_PKG_VERSION"),
            },
        }),
    )?;
    if let Some(err) = init_resp.get("error") {
        return Err(io_other(std::io::Error::other(format!(
            "MCP initialize failed: {err}"
        ))));
    }
    eprintln!("[bridge] MCP initialize OK");
    child.notify("notifications/initialized", json!({}))?;

    let listener = TcpListener::bind(&args.bind)?;
    eprintln!("[bridge] listening on {}", args.bind);
    let shared = Arc::new(Mutex::new(child));

    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let bridge = shared.clone();
                let tool = args.tool.clone();
                let arg_key = args.arg_key.clone();
                thread::spawn(move || {
                    if let Err(e) = handle_client(s, bridge, tool, arg_key) {
                        eprintln!("[bridge] client error: {e}");
                    }
                });
            }
            Err(e) => eprintln!("[bridge] accept error: {e}"),
        }
    }
    Ok(())
}

fn handle_client(
    stream: TcpStream,
    bridge: Arc<Mutex<McpChild>>,
    tool: String,
    arg_key: String,
) -> std::io::Result<()> {
    let writer = stream.try_clone()?;
    let mut writer = writer;
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let line = line?;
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
            "ask" => {
                let query = params.get("query").and_then(|q| q.as_str()).unwrap_or("");
                let result = call_tool(&bridge, &tool, &arg_key, query);
                match result {
                    Ok(text) => json!({"jsonrpc":"2.0","id":id,"result":{"text": text}}),
                    Err(e) => json!({
                        "jsonrpc":"2.0","id":id,
                        "error":{"code":-32000,"message": format!("{e}")},
                    }),
                }
            }
            other => json!({
                "jsonrpc":"2.0","id":id,
                "error":{"code":-32601,"message":format!("method not found: {other}")},
            }),
        };
        writeln!(writer, "{response}")?;
        writer.flush()?;
    }
    Ok(())
}

fn call_tool(
    bridge: &Arc<Mutex<McpChild>>,
    tool: &str,
    arg_key: &str,
    query: &str,
) -> std::io::Result<String> {
    let resp = {
        let mut child = bridge.lock().unwrap();
        child.request(
            "tools/call",
            json!({
                "name": tool,
                "arguments": { arg_key: query },
            }),
        )?
    };
    if let Some(err) = resp.get("error") {
        return Err(io_other(std::io::Error::other(format!(
            "tools/call: {err}"
        ))));
    }
    let result = resp
        .get("result")
        .ok_or_else(|| std::io::Error::other("missing result"))?;
    // MCP returns content as an array of blocks; pick the first text block.
    if let Some(content) = result.get("content").and_then(|c| c.as_array()) {
        for block in content {
            if block.get("type").and_then(|t| t.as_str()) == Some("text") {
                if let Some(text) = block.get("text").and_then(|t| t.as_str()) {
                    return Ok(text.to_string());
                }
            }
        }
    }
    // Fallback: stringify whatever's there.
    Ok(result.to_string())
}
