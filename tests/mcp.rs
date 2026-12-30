use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use qantara::mcp::{parse_json, Json};

fn run_session(lines: &[&str]) -> Vec<String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        for line in lines {
            writeln!(stdin, "{}", line).unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "qantara-mcp exited with {:?}; stderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.to_string())
        .collect()
}

fn content_text(reply: &str) -> (String, bool) {
    let v = parse_json(reply).expect("reply is valid JSON");
    let result = v.get("result").expect("reply has result");
    let is_error = result.get("isError").and_then(|x| x.as_bool()).unwrap_or(false);
    let text = match result.get("content") {
        Some(Json::Arr(items)) => match items.first() {
            Some(item) => item
                .get("text")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            None => String::new(),
        },
        _ => String::new(),
    };
    (text, is_error)
}

#[test]
fn initialize_list_and_ping() {
    let replies = run_session(&[
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"0.1"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#,
    ]);
    assert_eq!(
        replies.len(),
        3,
        "expected 3 replies (notification is silent): {:?}",
        replies
    );

    let init = parse_json(&replies[0]).unwrap();
    let result = init.get("result").unwrap();
    assert_eq!(
        result.get("serverInfo").and_then(|s| s.get("name")).and_then(|x| x.as_str()),
        Some("qantara-mcp")
    );
    assert_eq!(
        result.get("serverInfo").and_then(|s| s.get("version")).and_then(|x| x.as_str()),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        result.get("protocolVersion").and_then(|x| x.as_str()),
        Some("2024-11-05")
    );
    assert!(result.get("capabilities").and_then(|c| c.get("tools")).is_some());

    let list = parse_json(&replies[1]).unwrap();
    let tools = match list.get("result").and_then(|r| r.get("tools")) {
        Some(Json::Arr(items)) => items.clone(),
        other => panic!("expected tools array, got {:?}", other),
    };
    let names: Vec<String> = tools
        .iter()
        .filter_map(|t| t.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
        .collect();
    for expected in ["convert", "check", "verify", "version"] {
        assert!(
            names.iter().any(|n| n == expected),
            "missing tool {}: {:?}",
            expected,
            names
        );
    }

    let ping = parse_json(&replies[2]).unwrap();
    assert_eq!(ping.get("id").cloned(), Some(Json::Num(3.0)));
    assert!(ping.get("result").is_some());
}

#[test]
fn convert_check_and_version_tools() {
    let convert = r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"convert","arguments":{"source":"x = 1\nprint(x + 2)\n"}}}"#;
    let check_ok = r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"check","arguments":{"source":"x = 1\nprint(x)\n"}}}"#;
    let check_bad = r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"check","arguments":{"source":"x = 1\ny = (2 +\n"}}}"#;
    let version = r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"version","arguments":{}}}"#;
    let replies = run_session(&[convert, check_ok, check_bad, version]);
    assert_eq!(replies.len(), 4);

    let (code, is_error) = content_text(&replies[0]);
    assert!(!is_error, "convert returned an error: {}", code);
    assert!(code.contains("fn main()"), "got: {}", code);
    assert!(code.contains("println!"), "got: {}", code);

    let (ok_text, ok_error) = content_text(&replies[1]);
    assert!(!ok_error, "check returned an error: {}", ok_text);
    assert_eq!(ok_text.trim(), "ok");

    let (bad_text, bad_error) = content_text(&replies[2]);
    assert!(bad_error, "expected a tool error, got: {}", bad_text);
    assert!(bad_text.contains("line 2"), "expected a line number, got: {}", bad_text);

    let (ver_text, ver_error) = content_text(&replies[3]);
    assert!(!ver_error);
    assert!(ver_text.contains(env!("CARGO_PKG_VERSION")), "got: {}", ver_text);
}

#[test]
fn unknown_method_and_parse_error() {
    let replies = run_session(&[
        r#"{"jsonrpc":"2.0","id":8,"method":"does/not/exist"}"#,
        r#"not json at all"#,
    ]);
    assert_eq!(replies.len(), 2);
    let first = parse_json(&replies[0]).unwrap();
    let err = first.get("error").expect("error object");
    assert_eq!(err.get("code").cloned(), Some(Json::Num(-32601.0)));
    let second = parse_json(&replies[1]).unwrap();
    let err2 = second.get("error").expect("error object");
    assert_eq!(err2.get("code").cloned(), Some(Json::Num(-32700.0)));
}

#[test]
fn verify_tool_compiles_and_matches_python() {
    let req = r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"verify","arguments":{"source":"x = 2\ny = 3\nprint(x * y)\n"}}}"#;
    let replies = run_session(&[req]);
    assert_eq!(replies.len(), 1);
    let (text, is_error) = content_text(&replies[0]);
    if text.contains("rustc not found") {
        assert!(is_error);
        return;
    }
    assert!(!is_error, "verify failed: {}", text);
    let summary = parse_json(&text).expect("summary is JSON");
    assert_eq!(summary.get("compiled").and_then(|x| x.as_bool()), Some(true), "{}", text);
    assert_eq!(
        summary.get("output_match").and_then(|x| x.as_bool()),
        Some(true),
        "{}",
        text
    );
}

#[test]
fn binary_help_and_version_flags() {
    let help = Command::new(env!("CARGO_BIN_EXE_qantara-mcp"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("USAGE"), "got: {}", text);

    let version = Command::new(env!("CARGO_BIN_EXE_qantara-mcp"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    let vtext = String::from_utf8_lossy(&version.stdout);
    assert!(vtext.contains(env!("CARGO_PKG_VERSION")), "got: {}", vtext);
}


// ---------------------------------------------------------------------------
// Streamable HTTP transport tests
// ---------------------------------------------------------------------------

struct ServerGuard(Child);

impl Drop for ServerGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    l.local_addr().unwrap().port()
}

fn health_ok(port: u16) -> bool {
    let mut stream = match TcpStream::connect(("127.0.0.1", port)) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req = format!(
        "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        port
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let _ = stream.flush();
    let mut raw = Vec::new();
    if stream.read_to_end(&mut raw).is_err() {
        return false;
    }
    let text = String::from_utf8_lossy(&raw);
    text.starts_with("HTTP/1.1 200") && text.contains("ok")
}

fn wait_port(port: u16) {
    for _ in 0..200 {
        if health_ok(port) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("HTTP server did not answer /health on port {}", port);
}

fn spawn_http(port: u16, env: &[(&str, &str)]) -> ServerGuard {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_qantara-mcp"));
    cmd.arg("--http").arg(format!("127.0.0.1:{}", port));
    for (k, v) in env {
        cmd.env(k, v);
    }
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn qantara-mcp --http");
    wait_port(port);
    ServerGuard(child)
}

fn http_roundtrip(port: u16, request: &str) -> (u16, String, String) {
    let mut stream = {
        let mut last_err = None;
        let mut connected = None;
        for _ in 0..40 {
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(s) => {
                    connected = Some(s);
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
        }
        connected.unwrap_or_else(|| panic!("connect to server failed: {:?}", last_err))
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    stream.flush().unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("0")
        .parse()
        .unwrap_or(0);
    let headers = head.to_ascii_lowercase();
    (status, headers, body.to_string())
}

fn http_post(port: u16, path: &str, body: &str, extra_headers: &[&str]) -> (u16, String, String) {
    let mut headers = String::new();
    for h in extra_headers {
        headers.push_str(h);
        headers.push_str("\r\n");
    }
    let req = format!(
        "POST {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\n{}\r\n{}",
        path,
        port,
        body.len(),
        headers,
        body
    );
    http_roundtrip(port, &req)
}

fn http_transport_case() {
    let port = free_port();
    let _guard = spawn_http(port, &[]);

    // GET /health
    let health_req = format!(
        "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\n\r\n",
        port
    );
    let (status, _, body) = http_roundtrip(port, &health_req);
    assert_eq!(status, 200, "health status");
    assert_eq!(body.trim(), "ok");

    // GET /mcp -> 405
    let get_mcp = format!(
        "GET /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\n\r\n",
        port
    );
    let (status, headers, _) = http_roundtrip(port, &get_mcp);
    assert_eq!(status, 405, "GET /mcp should be 405");
    assert!(headers.contains("allow:"), "405 should carry Allow: {}", headers);

    // OPTIONS preflight
    let options = format!(
        "OPTIONS /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://localhost:3000\r\nContent-Length: 0\r\n\r\n",
        port
    );
    let (status, _, _) = http_roundtrip(port, &options);
    assert!(status == 204 || status == 200, "OPTIONS status: {}", status);

    // initialize
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"http-test","version":"0.1"}}}"#;
    let (status, headers, body) = http_post(port, "/mcp", init, &[]);
    assert_eq!(status, 200, "initialize status, body: {}", body);
    assert!(
        headers.contains("content-type: application/json"),
        "content type: {}",
        headers
    );
    let v = parse_json(&body).expect("initialize JSON");
    let result = v.get("result").expect("result");
    assert_eq!(
        result
            .get("serverInfo")
            .and_then(|s| s.get("name"))
            .and_then(|x| x.as_str()),
        Some("qantara-mcp")
    );

    // notification -> 202 with empty body
    let (status, _, _) = http_post(
        port,
        "/mcp",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        &[],
    );
    assert_eq!(status, 202, "notification should be accepted");

    // tools/list
    let (status, _, body) = http_post(
        port,
        "/mcp",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        &[],
    );
    assert_eq!(status, 200);
    let list = parse_json(&body).expect("list JSON");
    let tools = match list.get("result").and_then(|r| r.get("tools")) {
        Some(Json::Arr(items)) => items.clone(),
        other => panic!("expected tools array, got {:?}", other),
    };
    let names: Vec<String> = tools
        .iter()
        .filter_map(|t| t.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
        .collect();
    for expected in ["convert", "check", "verify", "version"] {
        assert!(names.iter().any(|n| n == expected), "missing {}", expected);
    }

    // convert
    let convert = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"convert","arguments":{"source":"x = 1\nprint(x + 2)\n"}}}"#;
    let (status, _, body) = http_post(port, "/mcp", convert, &[]);
    assert_eq!(status, 200);
    let reply = parse_json(&body).expect("convert JSON");
    let (text, is_error) = content_text_inline(&reply);
    assert!(!is_error, "convert error: {}", text);
    assert!(text.contains("fn main()"), "got: {}", text);

    // batch request (array) -> array of replies in one response
    let batch = r#"[{"jsonrpc":"2.0","id":4,"method":"ping"},{"jsonrpc":"2.0","id":5,"method":"ping"}]"#;
    let (status, _, body) = http_post(port, "/mcp", batch, &[]);
    assert_eq!(status, 200);
    let parsed = parse_json(&body).expect("batch JSON");
    match parsed {
        Json::Arr(items) => assert_eq!(items.len(), 2, "batch replies"),
        other => panic!("expected array, got {:?}", other),
    }

    // Bad origin -> 403
    let (status, _, _) = http_post(
        port,
        "/mcp",
        r#"{"jsonrpc":"2.0","id":6,"method":"ping"}"#,
        &["Origin: http://evil.example"],
    );
    assert_eq!(status, 403, "bad origin should be forbidden");

    // Localhost origin is allowed
    let (status, _, _) = http_post(
        port,
        "/mcp",
        r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#,
        &["Origin: http://localhost:3000"],
    );
    assert_eq!(status, 200, "localhost origin should be allowed");
}

#[test]
fn http_transport_initialize_list_convert_and_health() {
    // Run the full roundtrip twice to catch startup/connect races.
    http_transport_case();
    http_transport_case();
}

fn content_text_inline(v: &Json) -> (String, bool) {
    let result = match v.get("result") {
        Some(r) => r,
        None => return (String::new(), true),
    };
    let is_error = result
        .get("isError")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let text = match result.get("content") {
        Some(Json::Arr(items)) => match items.first() {
            Some(item) => item
                .get("text")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            None => String::new(),
        },
        _ => String::new(),
    };
    (text, is_error)
}

#[test]
fn http_transport_token_auth() {
    let port = free_port();
    let _guard = spawn_http(port, &[("QANTARA_MCP_TOKEN", "s3cret-token")]);
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;

    let (status, _, _) = http_post(port, "/mcp", ping, &[]);
    assert_eq!(status, 401, "missing token should be 401");

    let (status, _, _) = http_post(port, "/mcp", ping, &["Authorization: Bearer wrong"]);
    assert_eq!(status, 401, "wrong token should be 401");

    let (status, _, body) = http_post(
        port,
        "/mcp",
        ping,
        &["Authorization: Bearer s3cret-token"],
    );
    assert_eq!(status, 200, "valid bearer token, body: {}", body);

    let (status, _, body) = http_post(port, "/mcp?token=s3cret-token", ping, &[]);
    assert_eq!(status, 200, "valid query token, body: {}", body);

    // /health stays open
    let health_req = format!(
        "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\n\r\n",
        port
    );
    let (status, _, _) = http_roundtrip(port, &health_req);
    assert_eq!(status, 200);
}

#[test]
fn repair_request_and_try_fix_tools() {
    let broken = "x = 1\\ny = nope_var\\nprint(y)\\n";
    let fixed = "x = 1\\ny = x + 1\\nprint(y)\\n";
    let list = r#"{"jsonrpc":"2.0","id":61,"method":"tools/list"}"#;
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":62,"method":"tools/call","params":{{"name":"repair_request","arguments":{{"source":"{}","filename":"app.py"}}}}}}"#,
        broken
    );
    let try_bad = format!(
        r#"{{"jsonrpc":"2.0","id":63,"method":"tools/call","params":{{"name":"try_fix","arguments":{{"source":"{}"}}}}}}"#,
        broken
    );
    let try_good = format!(
        r#"{{"jsonrpc":"2.0","id":64,"method":"tools/call","params":{{"name":"try_fix","arguments":{{"source":"{}"}}}}}}"#,
        fixed
    );
    let replies = run_session(&[list, &req, &try_bad, &try_good]);
    assert_eq!(replies.len(), 4);

    let listed = parse_json(&replies[0]).unwrap();
    let names: Vec<String> = match listed.get("result").and_then(|r| r.get("tools")) {
        Some(Json::Arr(items)) => items
            .iter()
            .filter_map(|t| t.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
            .collect(),
        other => panic!("expected tools array, got {:?}", other),
    };
    for tool in ["repair_request", "try_fix"] {
        assert!(names.iter().any(|n| n == tool), "missing tool {}", tool);
    }

    let (payload_text, payload_err) = content_text(&replies[1]);
    assert!(!payload_err, "repair_request error: {}", payload_text);
    let payload = parse_json(&payload_text).expect("repair_request returns JSON");
    assert_eq!(
        payload.get("language").and_then(|x| x.as_str()),
        Some("py")
    );
    assert_eq!(
        payload.get("file").and_then(|x| x.as_str()),
        Some("app.py")
    );
    assert!(payload.get("source").and_then(|x| x.as_str()).is_some());
    match payload.get("errors") {
        Some(Json::Arr(items)) => {
            assert!(!items.is_empty(), "expected conversion errors");
            for key in ["code", "line", "column", "message", "help"] {
                assert!(items[0].get(key).is_some(), "missing error field {}", key);
            }
        }
        other => panic!("expected errors array, got {:?}", other),
    }
    match payload.get("supported") {
        Some(Json::Arr(items)) => assert!(!items.is_empty()),
        other => panic!("expected supported array, got {:?}", other),
    }

    let (bad_text, bad_err) = content_text(&replies[2]);
    assert!(!bad_err, "try_fix should return JSON, not a tool error: {}", bad_text);
    let bad_json = parse_json(&bad_text).expect("try_fix returns JSON");
    assert_eq!(bad_json.get("ok").and_then(|x| x.as_bool()), Some(false));
    match bad_json.get("errors") {
        Some(Json::Arr(items)) => {
            assert!(!items.is_empty());
            assert!(items[0].get("code").is_some());
        }
        other => panic!("expected errors array, got {:?}", other),
    }

    let (good_text, good_err) = content_text(&replies[3]);
    assert!(!good_err, "try_fix failed: {}", good_text);
    let good_json = parse_json(&good_text).expect("try_fix returns JSON");
    assert_eq!(good_json.get("ok").and_then(|x| x.as_bool()), Some(true));
    let rust = good_json
        .get("rust")
        .and_then(|x| x.as_str())
        .expect("rust field");
    assert!(rust.contains("fn main()"), "rust: {}", rust);
}
