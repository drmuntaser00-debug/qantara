//! Tests for the Go frontend (v0.29.0).
//!
//! Every `fixtures_go/*.go` file is translated to Rust, compiled with rustc,
//! run, and its stdout compared byte-for-byte with `go run <file>`. When go
//! is not installed the comparison test skips gracefully with a clear message.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures_go")
}

fn go_available() -> bool {
    Command::new("go")
        .arg("version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn rustc_build(name: &str, tmp: &Path, rust: &str) -> PathBuf {
    let rs_path = tmp.join(format!("{}.rs", name));
    let bin_path = tmp.join(name);
    fs::write(&rs_path, rust).unwrap();
    let rc = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc is required for the Go fixture tests");
    assert!(
        rc.status.success(),
        "{}: rustc failed:\n{}\n--- generated ---\n{}",
        name,
        String::from_utf8_lossy(&rc.stderr),
        rust
    );
    bin_path
}

#[test]
fn go_fixtures_match_go() {
    let dir = fixture_dir();
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("fixtures_go folder")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map(|x| x == "go").unwrap_or(false))
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "no Go fixtures found");
    if !go_available() {
        eprintln!(
            "SKIP go_fixtures_match_go: go not found in PATH ({} fixtures not compared); install Go to run them",
            entries.len()
        );
        return;
    }
    let tmp = std::env::temp_dir().join(format!("qantara_go_test_{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let gocache = tmp.join("gocache");
    fs::create_dir_all(&gocache).unwrap();
    for go_file in entries {
        let name = go_file.file_stem().unwrap().to_string_lossy().to_string();
        let src = fs::read_to_string(&go_file).unwrap();
        let rust = qantara::go::convert(&src)
            .unwrap_or_else(|e| panic!("{}: Go convert failed: {}", name, e));
        let bin_path = rustc_build(&format!("go_{}", name), &tmp, &rust);
        let go_out = Command::new("go")
            .arg("run")
            .arg(&go_file)
            .current_dir(&tmp)
            .env("GOCACHE", &gocache)
            .env("GO111MODULE", "off")
            .output()
            .expect("go is available");
        assert!(
            go_out.status.success(),
            "{}: go run failed: {}",
            name,
            String::from_utf8_lossy(&go_out.stderr)
        );
        let rs_out = Command::new(&bin_path).current_dir(&tmp).output().unwrap();
        assert!(
            rs_out.status.success(),
            "{}: rust binary failed:\n{}\n--- generated ---\n{}",
            name,
            String::from_utf8_lossy(&rs_out.stderr),
            rust
        );
        assert_eq!(
            String::from_utf8_lossy(&rs_out.stdout),
            String::from_utf8_lossy(&go_out.stdout),
            "{}: output differs from go run\n--- generated ---\n{}",
            name,
            rust
        );
    }
}

#[test]
fn go_convert_produces_standalone_rust() {
    let rust = qantara::convert_go("package main\n\nimport \"fmt\"\n\nfunc main() {\n\tx := 2\n\tfmt.Println(x + 3)\n}\n").unwrap();
    assert!(rust.contains("fn main()"), "no main");
    assert!(rust.contains("trait GoStr"), "printing helper missing");
    assert!(rust.contains("let mut x: i64 = 2;"), "typed local missing: {}", rust);
    assert!(
        rust.starts_with("#![allow("),
        "generated file should open with an allow attribute"
    );
}

#[test]
fn go_check_reports_line_and_column() {
    let err = qantara::go::check("package main\n\nfunc main() {\n    x := ;\n}\n").unwrap_err();
    assert!(err.contains("line 4:10:"), "got: {}", err);
    let err2 = qantara::go::check("package main\n\nfunc main( {\n}\n").unwrap_err();
    assert!(err2.contains("line 3:"), "got: {}", err2);
    assert!(qantara::go::check("package main\n\nfunc main() {\n}\n").is_ok());
}

#[test]
fn go_convert_rejects_unsupported_features() {
    let bad_import = qantara::go::convert("package main\n\nimport \"net/http\"\n\nfunc main() {}\n").unwrap_err();
    assert!(bad_import.contains("unsupported import"), "got: {}", bad_import);

    let pkg = qantara::go::convert("package lib\n\nfunc main() {}\n").unwrap_err();
    assert!(pkg.contains("package main"), "got: {}", pkg);

    let chan = qantara::go::convert("package main\n\nfunc main() {\n\tch := make(chan int)\n\t_ = ch\n}\n").unwrap_err();
    assert!(chan.contains("not supported"), "got: {}", chan);

    let iface = qantara::go::convert("package main\n\nfunc main() {\n\tvar x interface{}\n\t_ = x\n}\n").unwrap_err();
    assert!(iface.contains("not supported"), "got: {}", iface);

    let goroutine = qantara::go::convert("package main\n\nfunc f() {}\n\nfunc main() {\n\tgo f()\n}\n").unwrap_err();
    assert!(goroutine.contains("not supported"), "got: {}", goroutine);

    let verb = qantara::go::convert("package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Printf(\"%x\\n\", 255)\n}\n").unwrap_err();
    assert!(verb.contains("unsupported fmt verb"), "got: {}", verb);

    let unknown = qantara::go::convert("package main\n\nfunc main() {\n\tfoo(1)\n}\n").unwrap_err();
    assert!(unknown.contains("unknown function 'foo'"), "got: {}", unknown);

    let slice_sort = qantara::go::convert("package main\n\nimport \"sort\"\n\nfunc main() {\n\ts := []int{2, 1}\n\tsort.Slice(s, less)\n}\n").unwrap_err();
    assert!(slice_sort.contains("sort.Slice is not supported"), "got: {}", slice_sort);

    let nil_value = qantara::go::convert("package main\n\nfunc main() {\n\tx := 1\n\ty := nil\n\t_ = x + y\n}\n").unwrap_err();
    assert!(nil_value.contains("nil"), "got: {}", nil_value);

    let nil_print = qantara::go::convert("package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Println(nil)\n}\n").unwrap_err();
    assert!(nil_print.contains("nil"), "got: {}", nil_print);

    let tuple_single = qantara::go::convert("package main\n\nfunc f() (int, int) {\n\treturn 1, 2\n}\n\nfunc main() {\n\tx := f()\n\t_ = x\n}\n").unwrap_err();
    assert!(tuple_single.contains("multiple return values"), "got: {}", tuple_single);

    assert!(qantara::go::convert("package main\n\nvar g int = 1\n\nfunc main() {}\n").is_err());
}

#[test]
fn go_v028_supports_features() {
    assert!(qantara::go::convert("package main\n\nimport \"fmt\"\n\ntype P struct {\n\tX int\n}\n\nfunc (p P) Get() int {\n\treturn p.X\n}\n\nfunc main() {\n\tp := P{X: 1}\n\tfmt.Println(p.Get())\n}\n").is_ok());
    assert!(qantara::go::convert("package main\n\nimport \"fmt\"\n\nfunc main() {\n\ts := []int{1}\n\ts = append(s, 2)\n\tfmt.Println(s, len(s))\n}\n").is_ok());
    assert!(qantara::go::convert("package main\n\nimport \"fmt\"\n\nfunc main() {\n\tm := map[string]int{\"a\": 1}\n\tm[\"b\"] = 2\n\tfmt.Println(m[\"a\"], len(m))\n}\n").is_ok());
    assert!(qantara::go::convert("package main\n\nimport (\n\t\"fmt\"\n\t\"strconv\"\n\t\"strings\"\n)\n\nfunc main() {\n\tn, _ := strconv.Atoi(\"7\")\n\tfmt.Println(strings.ToUpper(strconv.Itoa(n)))\n}\n").is_ok());
    assert!(qantara::go::convert("package main\n\nimport \"fmt\"\n\nfunc main() {\n\tx := 3\n\tswitch x {\n\tcase 3:\n\t\tfmt.Println(\"three\")\n\tdefault:\n\t\tfmt.Println(\"other\")\n\t}\n}\n").is_ok());
    assert!(qantara::go::convert("package main\n\nimport \"fmt\"\n\ntype C struct {\n\tN int\n}\n\nfunc (c *C) Inc() {\n\tc.N++\n}\n\nfunc main() {\n\tc := C{}\n\tc.Inc()\n\tfmt.Println(c.N)\n}\n").is_ok());
}

#[test]
fn go_v029_supports_features() {
    let multi = qantara::go::convert("package main\n\nimport \"fmt\"\n\nfunc f() (int, int) {\n\treturn 1, 2\n}\n\nfunc main() {\n\ta, b := f()\n\tfmt.Println(a, b)\n}\n").unwrap();
    assert!(multi.contains("-> (i64, i64)"), "got: {}", multi);

    let errs = qantara::go::convert("package main\n\nimport (\n\t\"errors\"\n\t\"fmt\"\n)\n\nfunc g(n int) (int, error) {\n\tif n < 0 {\n\t\treturn 0, errors.New(\"neg\")\n\t}\n\treturn n, nil\n}\n\nfunc main() {\n\tv, err := g(3)\n\tif err != nil {\n\t\tfmt.Println(err)\n\t}\n\tfmt.Println(v, err == nil)\n}\n").unwrap();
    assert!(errs.contains("-> (i64, String)"), "got: {}", errs);
    assert!(errs.contains(".is_empty()"), "got: {}", errs);

    let defer_src = qantara::go::convert("package main\n\nimport \"fmt\"\n\nfunc main() {\n\tdefer fmt.Println(\"bye\")\n\tfmt.Println(\"hi\")\n}\n").unwrap();
    let first_print = defer_src.find("hi").unwrap_or(0);
    let bye = defer_src.rfind("bye").unwrap_or(0);
    assert!(bye > first_print, "defer should run after the body: {}", defer_src);

    assert!(qantara::go::convert("package main\n\nimport (\n\t\"fmt\"\n\t\"slices\"\n\t\"sort\"\n\t\"strconv\"\n\t\"strings\"\n)\n\nfunc main() {\n\tnums := []int{3, 1}\n\tsort.Ints(nums)\n\tslices.Sort(nums)\n\twords := []string{\"b\", \"a\"}\n\tsort.Strings(words)\n\tfmt.Println(strings.LastIndex(\"abc\", \"b\"), strings.TrimPrefix(\"hi\", \"h\"), strings.TrimSuffix(\"hi\", \"i\"))\n\tv, err := strconv.ParseInt(\"ff\", 16, 64)\n\tfmt.Println(v, err == nil, strconv.FormatInt(v, 16))\n}\n").is_ok());

    let conv = qantara::go::convert("package main\n\nimport \"fmt\"\n\nfunc main() {\n\ts := \"hi\"\n\tb := []byte(s)\n\tb[0] = 104\n\tfmt.Println(string(b), len(b), string(rune(65)))\n}\n").unwrap();
    assert!(conv.contains("from_utf8_lossy"), "got: {}", conv);

    let copies = qantara::go::convert("package main\n\nimport \"fmt\"\n\nfunc main() {\n\ta := []int{1, 2}\n\tb := make([]int, 2)\n\tn := copy(b, a)\n\tfmt.Println(n, b)\n}\n").unwrap();
    assert!(copies.contains(".clone()"), "got: {}", copies);

    assert!(qantara::go::convert("package main\n\nimport (\n\t\"fmt\"\n\t\"os\"\n)\n\nfunc main() {\n\tfmt.Println(len(os.Args) > 0)\n\tos.Exit(0)\n}\n").is_ok());
}

#[test]
fn go_cli_autodetects_extension_and_uses_lang_override() {
    let dir = std::env::temp_dir().join(format!("qantara_go_cli_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let go_path = dir.join("prog.go");
    fs::write(&go_path, "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Println(6 * 7)\n}\n").unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg(&go_path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("fn main()"), "got: {}", text);
    assert!(text.contains("trait GoStr"), "got: {}", text);

    let chk = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg(&go_path)
        .output()
        .unwrap();
    assert!(chk.status.success());
    assert_eq!(String::from_utf8_lossy(&chk.stdout).trim(), "ok");

    // --lang js forces the JavaScript parser, which rejects Go syntax.
    let forced_js = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--lang")
        .arg("js")
        .arg(&go_path)
        .output()
        .unwrap();
    assert!(!forced_js.status.success());

    // A .txt file with --lang go still goes through the Go frontend.
    let txt_path = dir.join("prog.txt");
    fs::write(&txt_path, "package main\n\nfunc main() {\n\tx := 1\n\t_ = x\n}\n").unwrap();
    let forced_go = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--lang=go")
        .arg(&txt_path)
        .output()
        .unwrap();
    assert!(
        forced_go.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&forced_go.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&forced_go.stdout).trim(), "ok");
}

#[test]
fn go_cli_reads_go_from_stdin_with_lang_flag() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--lang=go")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(b"package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Println(21 * 2)\n}\n")
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("fn main()"));
}

#[test]
fn go_diagnostics_json_has_line_and_column() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qantara"))
        .arg("--check")
        .arg("--json-diagnostics")
        .arg("--lang")
        .arg("go")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(b"package main\n\nfunc main() {\n    x := ;\n}\n")
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("\"line\":4"), "got: {}", text);
    assert!(text.contains("\"column\":10"), "got: {}", text);
}

#[test]
fn go_mcp_tools_accept_go_by_filename_or_lang() {
    let convert_src = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"convert","arguments":{"source":"package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Println(6 * 7)\n}\n","filename":"prog.go"}}}"#;
    let reply = qantara::mcp::handle_message(convert_src).unwrap();
    assert!(reply.contains("\"isError\":false"), "got: {}", reply);
    assert!(reply.contains("fn main()"), "got: {}", reply);
    assert!(reply.contains("trait GoStr"), "got: {}", reply);

    let check_src = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"check","arguments":{"source":"package main\n\nfunc main() {\n}\n","lang":"go"}}}"#;
    let reply2 = qantara::mcp::handle_message(check_src).unwrap();
    assert!(reply2.contains("\"isError\":false"), "got: {}", reply2);
    assert!(reply2.contains("\"text\":\"ok\""), "got: {}", reply2);

    let bad_src = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"check","arguments":{"source":"package main\nfunc main() {\n    x := ;\n}\n","lang":"go"}}}"#;
    let reply3 = qantara::mcp::handle_message(bad_src).unwrap();
    assert!(reply3.contains("\"isError\":true"), "got: {}", reply3);
    assert!(reply3.contains("line 3:10:"), "got: {}", reply3);

    let verify_src = r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"verify","arguments":{"source":"package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Println(21 * 2)\n}\n","filename":"prog.go","expected_stdout":"42\n"}}}"#;
    let reply4 = qantara::mcp::handle_message(verify_src).unwrap();
    assert!(reply4.contains("\"isError\":false"), "got: {}", reply4);
    assert!(reply4.contains("\\\"compiled\\\":true"), "got: {}", reply4);
    assert!(reply4.contains("\\\"output_match\\\":true"), "got: {}", reply4);

    let list_src = r#"{"jsonrpc":"2.0","id":5,"method":"tools/list"}"#;
    let reply5 = qantara::mcp::handle_message(list_src).unwrap();
    assert!(reply5.contains("Go"), "Go not mentioned in tool list: {}", reply5);
}
