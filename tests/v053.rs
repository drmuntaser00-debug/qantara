use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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
        .expect("rustc is required for v053 tests");
    assert!(
        rc.status.success(),
        "{}: rustc failed:\n{}\n--- generated ---\n{}",
        name,
        String::from_utf8_lossy(&rc.stderr),
        rust
    );
    bin_path
}

fn fnv64_hex(data: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

fn load_golden() -> HashMap<String, (String, usize)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join("INDEX.md");
    let text = fs::read_to_string(&path).expect("tests/golden/INDEX.md exists");
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(hash), Some(bytes)) = (parts.next(), parts.next(), parts.next()) {
            map.insert(
                name.to_string(),
                (hash.to_string(), bytes.parse::<usize>().unwrap_or(0)),
            );
        }
    }
    map
}

fn build_and_run(name: &str, src: &str) -> (String, String) {
    let rust = qantara::convert(src)
        .unwrap_or_else(|e| panic!("{}: convert failed: {}", name, e));
    let tmp = std::env::temp_dir().join(format!("qantara_v053_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let bin = rustc_build(name, &tmp, &rust);
    let out = Command::new(&bin).current_dir(&tmp).output().unwrap();
    assert!(
        out.status.success(),
        "{}: rust binary failed:\n{}\n--- generated ---\n{}",
        name,
        String::from_utf8_lossy(&out.stderr),
        rust
    );
    (String::from_utf8_lossy(&out.stdout).to_string(), rust)
}

#[test]
fn bs4_shim_find_select_and_text() {
    let src = r##"from bs4 import BeautifulSoup

html = '<div id="main" class="content wide"><h1 class="title">Hello</h1><p class="item">First <b>bold</b> item</p><p class="item special">Second &amp; last</p><a href="https://example.com/one" class="link">One</a><a href="https://example.com/two">Two</a><img src="pic.png" alt="pic"><!-- hidden --><p class="note">Line<br>Break</p></div>'
soup = BeautifulSoup(html, "html.parser")
print(soup.find("h1").name)
print(soup.find("h1").text)
print(soup.find("p", class_="item").get_text())
print(soup.find("p", class_="special").string)
print(soup.find("a", href=True)["href"])
print(soup.find("a", href="https://example.com/two").text)
print(soup.find("a", class_="link").get("href"))
print(soup.find("p", class_="note").get_text())
print(soup.find("img").get("src"), soup.find("img").has_attr("alt"))
print(len(soup.find_all("p")))
for a in soup.find_all("a", href=True):
    print(a["href"], a.text)
print(soup.select_one("#main h1.title").text)
print(len(soup.select("div p")))
print(soup.select_one("p.special").get_text())
print(soup.find("div", id="main").has_attr("id"))
"##;
    let (out, rust) = build_and_run("bs4_shim", src);
    assert!(rust.contains("struct QBsTag"), "runtime shim missing:\n{}", rust);
    assert!(rust.contains("fn __qbs_parse"), "html parser missing:\n{}", rust);
    assert!(
        !rust.contains("NotImplementedError"),
        "no stub may be generated:\n{}",
        rust
    );
    let expected = "h1\nHello\nFirst bold item\nSecond & last\nhttps://example.com/one\nTwo\nhttps://example.com/one\nLineBreak\npic.png True\n3\nhttps://example.com/one One\nhttps://example.com/two Two\nHello\n3\nSecond & last\nTrue\n";
    assert_eq!(out, expected);
}

#[test]
fn bs4_module_import_entities_and_raw_text() {
    let src = r##"import bs4

html = '<html><body><section><h2 class="head">A &amp; B &#39;C&#39; &lt;x&gt;</h2><p class="lead">Hello <i>world</i></p><script>if (a < b) { x = "<p>"; }</script><p id="after">After</p></section></body></html>'
soup = bs4.BeautifulSoup(html, "html.parser")
print(soup.find("h2").text)
print(soup.find("p", class_="lead").get_text())
print(soup.find("p", class_="lead").get_text(separator=" ", strip=True))
print(soup.find("script").string)
print(soup.find("p", id="after").text)
print(len(soup.find_all("p")))
print(soup.select_one("p#after").text)
"##;
    let (out, _) = build_and_run("bs4_module_import", src);
    let expected = "A & B 'C' <x>\nHello world\nHello world\nif (a < b) { x = \"<p>\"; }\nAfter\n2\nAfter\n";
    assert_eq!(out, expected);
}

#[test]
fn bs4_rejects_unknown_api() {
    let err = qantara::convert(
        "from bs4 import BeautifulSoup\nsoup = BeautifulSoup('<p>x</p>', 'html.parser')\nprint(soup.unknown_method())\n",
    )
    .unwrap_err();
    assert!(err.contains("not supported on bs4 tag"), "unexpected error: {}", err);
}

#[test]
fn bs4_fixture_matches_golden() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/102_v053_bs4.py");
    let src = fs::read_to_string(&fixture).expect("fixture exists");
    let (out, _) = build_and_run("fixture_102_v053_bs4", &src);
    let golden = load_golden();
    let (expected_hash, expected_len) = golden
        .get("102_v053_bs4")
        .unwrap_or_else(|| panic!("no golden entry for 102_v053_bs4"));
    assert_eq!(out.len(), *expected_len, "fixture stdout length differs");
    assert_eq!(&fnv64_hex(out.as_bytes()), expected_hash, "fixture stdout hash differs");
}
