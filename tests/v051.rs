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

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qantara_v051_{}_{}", name, std::process::id()));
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
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to server");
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

fn wait_port(port: u16, child: &mut std::process::Child, label: &str) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        if let Ok(Some(st)) = child.try_wait() {
            panic!("{} exited early with {:?}", label, st);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    panic!("{} did not start on port {}", label, port);
}

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let p = entry.path();
        let t = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir(&p, &t);
        } else {
            fs::copy(&p, &t).unwrap();
        }
    }
}

/// v0.51.0: dotenv shim reads .env, and a `None` default argument works.
#[test]
fn dotenv_shim_and_none_default() {
    let dir = temp_dir("dotenv");
    write(&dir.join(".env"), "FOO=bar\nBAZ=\"qux\"\n# comment\n");
    let src = "from dotenv import load_dotenv, dotenv_values\nimport os\n\ndef label(x=None):\n    if x:\n        return \"set\"\n    return \"empty\"\n\nok = load_dotenv()\nvals = dotenv_values(\".env\")\nprint(ok, os.environ.get(\"FOO\", \"\"), os.environ.get(\"BAZ\", \"\"), vals.get(\"FOO\", \"\"), label(), label(True))\n";
    let py = dir.join("m.py");
    write(&py, src);
    let rs = dir.join("m.rs");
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
    let exe = dir.join("m_bin");
    rustc_build(&rs, &exe);
    let run = Command::new(&exe).current_dir(&dir).output().unwrap();
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "True bar qux bar empty set"
    );
}

/// v0.51.0: app.config (item get/set/update/get), current_app, nested
/// @app.route handlers, app.app_context(), app.cli.add_command(), and the
/// mini Jinja engine (extends/block/for/{{ var.attr }}).
#[test]
fn flask_config_nested_routes_and_mini_jinja() {
    let dir = temp_dir("flask51");
    let port = free_port();
    write(&dir.join("templates/base.html"), "<html>{% block body %}{% endblock %}</html>");
    write(
        &dir.join("templates/index.html"),
        "{% extends \"base.html\" %}{% block body %}<h1>{{ title }}</h1>{% for it in items %}<p>{{ it.name }}</p>{% endfor %}{% endblock %}",
    );
    let src = r#"from flask import Flask, render_template, current_app

def noop():
    print("noop")

def make_app(opts=None):
    app = Flask(__name__)
    app.config["TITLE"] = "Demo"
    app.config.update({"MODE": "test"})
    if opts:
        app.config.update(opts)
    app.cli.add_command(noop)
    with app.app_context():
        pass
    def register_routes(app):
        @app.route("/")
        def index():
            items = [{"name": "one"}, {"name": "two"}]
            return render_template("index.html", title=current_app.config["TITLE"], items=items)
    register_routes(app)
    return app

if __name__ == "__main__":
    app = make_app({"MODE": "x"})
    print("MODE", app.config.get("MODE", "none"))
    app.run(host="127.0.0.1", port=PORT_PLACEHOLDER)
"#
    .replace("PORT_PLACEHOLDER", &port.to_string());
    let py = dir.join("app.py");
    write(&py, &src);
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
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_port(port, &mut child, "flask51 server");
    let (h, b) = http(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "headers: {}", h);
    assert_eq!(b, "<html><h1>Demo</h1><p>one</p><p>two</p></html>");
    let _ = child.kill();
    let _ = child.wait();
}

/// v0.51.0: the vendored MIT Flask+SQLite app (flask_notes) runs end to end:
/// converted in one file, compiled with cargo (rusqlite), served, and its
/// list/create flow (with flash messages) responds like the Flask app.
#[test]
fn flask_notes_runs_end_to_end() {
    let app_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/apps/flask_notes");
    let dir = temp_dir("flask_notes_run");
    let port = free_port();
    copy_dir(&app_dir.join("app"), &dir.join("app"));
    copy_dir(&app_dir.join("app/templates"), &dir.join("templates"));
    fs::copy(app_dir.join("config.py"), dir.join("config.py")).unwrap();
    let main_py = fs::read_to_string(app_dir.join("main.py")).unwrap();
    let main_py = main_py.replace("port=5000", &format!("port={}", port));
    write(&dir.join("main.py"), &main_py);
    let rs = dir.join("src/main.rs");
    fs::create_dir_all(dir.join("src")).unwrap();
    let out = Command::new(bin())
        .current_dir(&dir)
        .arg("main.py")
        .arg("-o")
        .arg(&rs)
        .arg("--lenient")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "qantara failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let gen = fs::read_to_string(&rs).unwrap();
    assert!(
        !gen.contains("NotImplementedError: qantara could not translate"),
        "flask_notes still has translator stubs:\n{}",
        gen.lines()
            .filter(|l| l.contains("NotImplementedError: qantara"))
            .take(5)
            .collect::<Vec<_>>()
            .join("\n")
    );
    write(
        &dir.join("Cargo.toml"),
        "[package]\nname = \"flask_notes_app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nrusqlite = { version = \"0.31\", features = [\"bundled\"] }\n",
    );
    let target = dir.join("target");
    let build = Command::new(cargo_cmd())
        .arg("build")
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "cargo build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let exe = target.join("debug").join("flask_notes_app");
    let mut child = Command::new(&exe)
        .current_dir(&dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_port(port, &mut child, "flask_notes server");
    let (h, b) = http(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(h.starts_with("HTTP/1.1 200"), "headers: {}", h);
    assert!(b.contains("<h1>Notes</h1>"), "body: {}", b);
    assert!(b.contains("No notes yet."), "body: {}", b);
    let form = "title=First+note&content=Body+text";
    let req = format!(
        "POST /notes HTTP/1.1\r\nHost: x\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        form.len(),
        form
    );
    let (h2, _) = http(port, &req);
    assert!(h2.starts_with("HTTP/1.1 302"), "headers: {}", h2);
    assert!(h2.to_ascii_lowercase().contains("location: /"), "headers: {}", h2);
    let (_, b2) = http(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(b2.contains("<h3>First note</h3>"), "body: {}", b2);
    assert!(b2.contains("<p>Body text</p>"), "body: {}", b2);
    assert!(b2.contains("Note created successfully."), "body: {}", b2);
    let empty = "title=&content=";
    let req3 = format!(
        "POST /notes HTTP/1.1\r\nHost: x\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        empty.len(),
        empty
    );
    let (h3, _) = http(port, &req3);
    assert!(h3.starts_with("HTTP/1.1 302"), "headers: {}", h3);
    let (_, b3) = http(port, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert!(b3.contains("Title and content are required."), "body: {}", b3);
    let _ = child.kill();
    let _ = child.wait();
}

/// v0.51.0: project build of flask_notes closes the Flask-cycle gaps: dotenv
/// is a shim module, and the routes/db/tables/init-db functions link across
/// files instead of staying translator stubs.
#[test]
fn vendored_flask_app_project_links() {
    let app_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/apps/flask_notes");
    let out_dir = temp_dir("flask_notes_project");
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
        "qantara build failed:
{}
{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report = fs::read_to_string(out_dir.join("report.json")).unwrap();
    assert!(report.contains("\"converted\": 7"), "report: {}", report);
    assert!(report.contains("\"skipped\": 5"), "report: {}", report);
    assert!(report.contains("\"error\": 0"), "report: {}", report);
    assert!(report.contains("\"stubs\": 0"), "report: {}", report);
    assert!(!report.contains("\"module\": \"dotenv\""), "report: {}", report);
    let db = fs::read_to_string(out_dir.join("src/py/app_db.rs")).unwrap();
    assert!(
        !db.contains("NotImplementedError: qantara could not translate"),
        "get_connection must be translated in app_db"
    );
    // v0.52.0: shared runtime module makes module-local runtime types
    // (QVal/QFlask/QSqlConn/...) one identity across modules, so
    // get_connection links instead of staying a stub.
    let needle = "\"symbol\": \"get_connection\"";
    let pos = report.find(needle).unwrap_or_else(|| panic!("missing get_connection link: {}", report));
    let after = &report[pos..];
    let end = after.find('}').unwrap_or(after.len());
    assert!(
        after[..end].contains("\"status\": \"linked\""),
        "get_connection must link across modules with shared runtime: {}",
        &after[..end]
    );
    assert!(
        !report.contains("\"status\": \"stub\""),
        "project build must have no stub links left: {}",
        report
    );
}
