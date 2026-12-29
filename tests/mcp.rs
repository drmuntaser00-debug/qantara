use std::io::Write;
use std::process::{Command, Stdio};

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
