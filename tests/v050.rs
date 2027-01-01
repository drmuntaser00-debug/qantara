use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_qantara")
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn cargo_cmd() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

fn python_cmd() -> &'static str {
    if Command::new("python3").arg("--version").output().is_ok() {
        "python3"
    } else {
        "python"
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qantara_v050_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn rustc_build(rs: &Path, exe: &Path) {
    let out = Command::new("rustc")
        .arg("--edition=2021")
        .arg(rs)
        .arg("-o")
        .arg(exe)
        .output()
        .expect("rustc is required for this test");
    assert!(
        out.status.success(),
        "rustc failed:\n{}\n--- generated ---\n{}",
        String::from_utf8_lossy(&out.stderr),
        fs::read_to_string(rs).unwrap_or_default()
    );
}

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

fn http(port: u16, raw_req: &str) -> (String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to flask server");
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    stream.write_all(raw_req.as_bytes()).unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    match text.find("\r\n\r\n") {
        Some(i) => (text[..i].to_string(), text[i + 4..].to_string()),
        None => (text, String::new()),
    }
}

const FLASK_APP: &str = r#"from flask import Flask, render_template_string, render_template, request, redirect, url_for

app = Flask(__name__)

@app.route("/")
def index():
    name = request.args.get("name", "world")
    return render_template_string("<h1>Hello {{ name }}</h1>", name=name)

@app.route("/about")
def about():
    page = "qantara"
    return render_template("hello.html", name=page)

@app.route("/go")
def go():
    return redirect(url_for("about"))

@app.route("/echo", methods=["POST"])
def echo():
    msg = request.form.get("msg", "")
    return render_template_string("<p>{{ m }}</p>", m=msg)

if __name__ == "__main__":
    app.run(host="127.0.0.1", port=PORT_PLACEHOLDER)
"#;

/// v0.50.0: the minimal std-only Flask shim. A converted Flask app compiles
/// with plain rustc, serves pages (render_template_string / render_template),
/// reads query and form data, and redirects with url_for.
#[test]
fn flask_shim_serves_pages() {
    let dir = temp_dir("flask");
    let port = free_port();
    let src = FLASK_APP.replace("PORT_PLACEHOLDER", &port.to_string());
    let py = dir.join("app.py");
    write(&py, &src);
    write(&dir.join("templates").join("hello.html"), "<p>About {{ name }}</p>\n");
    let rs = dir.join("app.rs");
    let out = Command::new(bin())
        .arg(&py)
        .arg("-o")
        .arg(&rs)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "qantara failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let exe = dir.join("app_bin");
    rustc_build(&rs, &exe);
    let mut child = Command::new(&exe)
        .current_dir(&dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut up = false;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            up = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(up, "flask server did not start on port {}", port);
    let (h, b) = http(port, "GET /?name=qantara HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "headers: {}", h);
    assert_eq!(b, "<h1>Hello qantara</h1>");
    let (_, b2) = http(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(b2, "<h1>Hello world</h1>");
    let (_, b3) = http(port, "GET /about HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(b3.trim(), "<p>About qantara</p>");
    let (h4, _) = http(port, "GET /go HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(h4.starts_with("HTTP/1.1 302"), "headers: {}", h4);
    assert!(h4.to_ascii_lowercase().contains("location: /about"), "headers: {}", h4);
    let body = "msg=hello+there";
    let req = format!(
        "POST /echo HTTP/1.1\r\nHost: x\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let (_, b5) = http(port, &req);
    assert_eq!(b5, "<p>hello there</p>");
    let (h6, _) = http(port, "GET /missing HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(h6.starts_with("HTTP/1.1 404"), "headers: {}", h6);
    let _ = child.kill();
    let _ = child.wait();
}

/// v0.50.0 cycle 1: a real MIT Flask+SQLite project (vendored under
/// tests/apps/flask_notes) builds in lenient mode with flask recognized as a
/// supported shim module (not third-party) and the generated crate passes
/// `cargo check`.
#[test]
fn vendored_flask_app_builds() {
    let app_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/apps/flask_notes");
    let out_dir = temp_dir("flask_app_out");
    let out = Command::new(bin())
        .arg("build")
        .arg(&app_dir)
        .arg("-o")
        .arg(&out_dir)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "qantara build failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = fs::read_to_string(out_dir.join("report.json")).unwrap();
    assert!(report.contains("\"converted\": 7"), "report: {}", report);
    assert!(report.contains("\"skipped\": 5"), "report: {}", report);
    assert!(report.contains("\"error\": 0"), "report: {}", report);
    assert!(
        !report.contains("\"module\": \"dotenv\""),
        "dotenv is a supported shim module now, not third-party: {}",
        report
    );
    assert!(!report.contains("\"module\": \"flask\""), "flask should not be third-party: {}", report);
    assert!(!report.contains("\"module\": \"click\""), "click should not be third-party: {}", report);
    assert!(report.contains("\"symbol\": \"register_routes\""), "report: {}", report);
    let check = Command::new(cargo_cmd())
        .arg("check")
        .current_dir(&out_dir)
        .env("CARGO_TARGET_DIR", out_dir.join("target"))
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "cargo check failed:\n{}",
        String::from_utf8_lossy(&check.stderr)
    );
}

/// v0.50.0 small fix: Path.mkdir(parents=True, exist_ok=True) matches Python.
#[test]
fn pathlib_mkdir_parents_matches_python() {
    let dir = temp_dir("mkdir");
    let src = "from pathlib import Path\np = Path(\"a/b/c.txt\")\np.parent.mkdir(parents=True, exist_ok=True)\np.parent.mkdir(parents=True, exist_ok=True)\nprint(p.parent.exists(), p.parent.is_dir())\n";
    let py = dir.join("m.py");
    write(&py, src);
    let rs = dir.join("m.rs");
    let out = Command::new(bin()).arg(&py).arg("-o").arg(&rs).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let exe = dir.join("m_bin");
    rustc_build(&rs, &exe);
    let run = Command::new(&exe).current_dir(&dir).output().unwrap();
    let got = String::from_utf8_lossy(&run.stdout).to_string();
    let pyout = Command::new(python_cmd()).arg(&py).current_dir(&dir).output().unwrap();
    let want = String::from_utf8_lossy(&pyout.stdout).to_string();
    assert_eq!(got.trim(), want.trim(), "rust={:?} python={:?}", got, want);
}
