//! Minimal HTTP/1.1 transport for `qantara-mcp` (std only, no external crates).
//!
//! Routes: POST /mcp (JSON-RPC 2.0, single or batch), GET /mcp (405),
//! OPTIONS (preflight), GET /health (ok). Origin validation, optional bearer
//! token via QANTARA_MCP_TOKEN, 2 MB body limit.

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use crate::json::{parse_json, to_json_string, Json};
use crate::mcp::{handle_message, SERVER_VERSION};

fn error_response(id: Json, code: i64, message: &str) -> String {
    let obj = Json::Obj(vec![
        ("jsonrpc".to_string(), Json::Str("2.0".to_string())),
        ("id".to_string(), id),
        (
            "error".to_string(),
            Json::Obj(vec![
                ("code".to_string(), Json::Num(code as f64)),
                ("message".to_string(), Json::Str(message.to_string())),
            ]),
        ),
    ]);
    to_json_string(&obj)
}

// ---------------------------------------------------------------------------
// Streamable HTTP transport (std-only, one request per connection)
// ---------------------------------------------------------------------------

const MAX_BODY: usize = 2 * 1024 * 1024;

/// Serve MCP over HTTP/1.1 on `addr` (e.g. `127.0.0.1:8765`).
/// Routes: `POST /mcp` (JSON-RPC), `GET /mcp` (405), `OPTIONS` (preflight),
/// `GET /health` (ok). Binds until the process is stopped.
pub fn run_http(addr: &str) -> i32 {
    let listener = match TcpListener::bind(addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("error: cannot bind {}: {}", addr, e);
            return 1;
        }
    };
    eprintln!(
        "qantara-mcp {} listening on http://{} (POST /mcp, GET /health)",
        SERVER_VERSION, addr
    );
    for stream in listener.incoming() {
        match stream {
            Ok(mut s) => {
                std::thread::spawn(move || {
                    let _ = handle_http(&mut s);
                });
            }
            Err(e) => eprintln!("http accept error: {}", e),
        }
    }
    0
}

fn find_head_end(buf: &[u8]) -> Option<usize> {
    if buf.len() < 4 {
        return None;
    }
    for i in 0..=buf.len() - 4 {
        if buf[i] == b'\r' && buf[i + 1] == b'\n' && buf[i + 2] == b'\r' && buf[i + 3] == b'\n' {
            return Some(i);
        }
    }
    None
}

fn origin_allowed(origin: Option<&str>) -> bool {
    let origin = match origin {
        Some(o) if !o.trim().is_empty() => o.trim(),
        _ => return true,
    };
    if let Ok(allow) = std::env::var("QANTARA_MCP_ALLOW_ORIGIN") {
        let allow = allow.trim();
        if !allow.is_empty() && (allow == "*" || allow == origin) {
            return true;
        }
    }
    let lower = origin.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))
        .unwrap_or("");
    let host = rest.split('/').next().unwrap_or("");
    let hostname = if host.starts_with('[') {
        host.split(']').next().unwrap_or("").trim_start_matches('[')
    } else {
        host.split(':').next().unwrap_or("")
    };
    hostname == "localhost" || hostname == "127.0.0.1" || hostname == "::1"
}

fn token_ok(headers: &[(String, String)], target: &str) -> bool {
    let expected = match std::env::var("QANTARA_MCP_TOKEN") {
        Ok(t) if !t.is_empty() => t,
        _ => return true,
    };
    for (k, v) in headers {
        if k == "authorization" {
            let v = v.trim();
            let tok = v
                .strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "));
            if let Some(t) = tok {
                if t.trim() == expected {
                    return true;
                }
            }
        }
    }
    if let Some(q) = target.split('?').nth(1) {
        for pair in q.split('&') {
            if let Some(tok) = pair.strip_prefix("token=") {
                if tok == expected {
                    return true;
                }
            }
        }
    }
    false
}

fn send_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &str,
    extra: &[(&str, &str)],
) -> io::Result<()> {
    let mut s = String::new();
    s.push_str(&format!("HTTP/1.1 {} {}\r\n", status, reason));
    s.push_str(&format!("Content-Type: {}\r\n", content_type));
    s.push_str(&format!("Content-Length: {}\r\n", body.as_bytes().len()));
    s.push_str("Access-Control-Allow-Origin: *\r\n");
    s.push_str("Access-Control-Allow-Methods: POST, GET, OPTIONS\r\n");
    s.push_str("Access-Control-Allow-Headers: Content-Type, Authorization\r\n");
    for (k, v) in extra {
        s.push_str(&format!("{}: {}\r\n", k, v));
    }
    s.push_str("Connection: close\r\n\r\n");
    s.push_str(body);
    stream.write_all(s.as_bytes())?;
    stream.flush()
}

fn http_mcp_body(body: &str) -> (u16, String) {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return (
            400,
            error_response(Json::Null, -32600, "invalid request: empty body"),
        );
    }
    if trimmed.starts_with('[') {
        match parse_json(trimmed) {
            Ok(Json::Arr(items)) => {
                let mut replies: Vec<String> = Vec::new();
                for item in items {
                    let text = to_json_string(&item);
                    if let Some(r) = handle_message(&text) {
                        replies.push(r);
                    }
                }
                if replies.is_empty() {
                    return (202, String::new());
                }
                let mut out = String::from("[");
                for (i, r) in replies.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(r);
                }
                out.push(']');
                (200, out)
            }
            _ => (
                200,
                error_response(Json::Null, -32700, "parse error: invalid batch"),
            ),
        }
    } else {
        match handle_message(trimmed) {
            Some(r) => (200, r),
            None => (202, String::new()),
        }
    }
}

fn handle_http(stream: &mut TcpStream) -> io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let mut buf: Vec<u8> = Vec::new();
    let mut temp = [0u8; 4096];
    let head_end;
    loop {
        if let Some(pos) = find_head_end(&buf) {
            head_end = pos;
            break;
        }
        if buf.len() > 64 * 1024 {
            return send_response(
                stream,
                431,
                "Request Header Fields Too Large",
                "text/plain",
                "headers too large",
                &[],
            );
        }
        let n = stream.read(&mut temp)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&temp[..n]);
    }
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let target = parts.next().unwrap_or("/").to_string();
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if let Some(idx) = line.find(':') {
            let k = line[..idx].trim().to_ascii_lowercase();
            let v = line[idx + 1..].trim().to_string();
            headers.push((k, v));
        } else if !line.is_empty() {
            let k = line.trim().to_ascii_lowercase();
            headers.push((k, String::new()));
        }
    }
    let header = |name: &str| -> Option<String> {
        headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    let content_length: usize = match header("content-length") {
        Some(v) => v.trim().parse().unwrap_or(0),
        None => 0,
    };
    if content_length > MAX_BODY {
        let body = error_response(Json::Null, -32600, "request body too large (max 2MB)");
        return send_response(
            stream,
            413,
            "Payload Too Large",
            "application/json",
            &body,
            &[],
        );
    }
    let body_start = head_end + 4;
    let mut body_bytes: Vec<u8> = buf[body_start..].to_vec();
    while body_bytes.len() < content_length {
        let need = content_length - body_bytes.len();
        let chunk_size = need.min(65536);
        let mut chunk = vec![0u8; chunk_size];
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        body_bytes.extend_from_slice(&chunk[..n]);
    }
    if body_bytes.len() < content_length {
        return send_response(
            stream,
            400,
            "Bad Request",
            "application/json",
            &error_response(Json::Null, -32600, "incomplete request body"),
            &[],
        );
    }
    let body =
        String::from_utf8_lossy(&body_bytes[..content_length.min(body_bytes.len())]).to_string();
    let path = target.split('?').next().unwrap_or("/").to_string();

    if method == "OPTIONS" {
        return send_response(stream, 204, "No Content", "text/plain", "", &[]);
    }
    if method == "GET" && path == "/health" {
        return send_response(stream, 200, "OK", "text/plain", "ok", &[]);
    }
    if path == "/mcp" && method == "GET" {
        return send_response(
            stream,
            405,
            "Method Not Allowed",
            "application/json",
            &error_response(Json::Null, -32600, "use POST /mcp"),
            &[("Allow", "POST, OPTIONS")],
        );
    }
    if path == "/mcp" && method == "POST" {
        let origin = header("origin");
        if !origin_allowed(origin.as_deref()) {
            return send_response(
                stream,
                403,
                "Forbidden",
                "application/json",
                &error_response(Json::Null, -32600, "origin not allowed"),
                &[],
            );
        }
        if !token_ok(&headers, &target) {
            return send_response(
                stream,
                401,
                "Unauthorized",
                "application/json",
                &error_response(Json::Null, -32600, "missing or invalid token"),
                &[("WWW-Authenticate", "Bearer")],
            );
        }
        let (status, reply) = http_mcp_body(&body);
        let reason = match status {
            200 => "OK",
            202 => "Accepted",
            400 => "Bad Request",
            _ => "OK",
        };
        return send_response(stream, status, reason, "application/json", &reply, &[]);
    }
    send_response(
        stream,
        404,
        "Not Found",
        "application/json",
        &error_response(Json::Null, -32600, "not found"),
        &[],
    )
}

