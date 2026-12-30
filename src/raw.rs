//! Source-level escape hatches for code qantara cannot translate itself:
//!
//! * `# qantara: raw-rust begin` ... `# qantara: raw-rust end`: the lines in
//!   between are copied verbatim into the generated Rust (module level, right
//!   before `fn main`) and removed from the Python source before parsing. The
//!   removed lines become blank lines so diagnostics keep their line numbers.
//! * `# qantara: rust-fn` on the line before a `def`: the function is still
//!   type-checked so call sites keep their types, but no Rust is generated for
//!   it; the hand-written Rust version comes from a raw-rust block.

pub struct RawExtract {
    pub source: String,
    pub blocks: Vec<String>,
    pub rust_fns: Vec<String>,
}

const BEGIN: &str = "# qantara: raw-rust begin";
const END: &str = "# qantara: raw-rust end";
const RUST_FN: &str = "# qantara: rust-fn";

pub fn extract(source: &str) -> Result<RawExtract, String> {
    let lines: Vec<&str> = source.lines().collect();
    let trailing_newline = source.ends_with('\n');
    let mut kept: Vec<&str> = Vec::new();
    let mut blocks: Vec<String> = Vec::new();
    let mut rust_fns: Vec<String> = Vec::new();
    let mut in_block = false;
    let mut cur: Vec<&str> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed == BEGIN {
            if in_block {
                return Err(
                    "nested '# qantara: raw-rust begin' block is not allowed".to_string()
                );
            }
            in_block = true;
            cur.clear();
            kept.push("");
            i += 1;
            continue;
        }
        if trimmed == END {
            if !in_block {
                return Err(
                    "'# qantara: raw-rust end' without a matching '# qantara: raw-rust begin'"
                        .to_string(),
                );
            }
            in_block = false;
            blocks.push(cur.join("\n"));
            kept.push("");
            i += 1;
            continue;
        }
        if in_block {
            cur.push(line);
            kept.push("");
            i += 1;
            continue;
        }
        if trimmed == RUST_FN {
            let mut j = i + 1;
            while j < lines.len() {
                let t = lines[j].trim();
                if t.is_empty() || t.starts_with('#') {
                    j += 1;
                } else {
                    break;
                }
            }
            if j >= lines.len() || !lines[j].trim_start().starts_with("def ") {
                return Err(
                    "'# qantara: rust-fn' must be followed by a 'def' line".to_string()
                );
            }
            let rest = lines[j].trim_start()[4..].trim_start();
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if name.is_empty() {
                return Err(
                    "'# qantara: rust-fn' must be followed by a named 'def'".to_string()
                );
            }
            rust_fns.push(name);
            kept.push(line);
            i += 1;
            continue;
        }
        kept.push(line);
        i += 1;
    }
    if in_block {
        return Err("unterminated raw-rust block (missing '# qantara: raw-rust end')".to_string());
    }
    let mut out = kept.join("\n");
    if trailing_newline {
        out.push('\n');
    }
    Ok(RawExtract {
        source: out,
        blocks,
        rust_fns,
    })
}
