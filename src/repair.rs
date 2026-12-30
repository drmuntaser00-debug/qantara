//! External "AI repair" hook (v0.32.0).
//!
//! Qantara stays deterministic and std-only: it never embeds an AI client
//! (std has no TLS). When conversion fails, `--repair-cmd` pipes a JSON
//! repair request (`{file, language, source, errors, supported}`) to an
//! external command on stdin, reads the revised source back from stdout
//! (JSON `{"source": "..."}` or raw source), and retries conversion.
//! The MCP tools `repair_request` and `try_fix` expose the same payload and
//! retry step to an AI client over MCP.

use std::io::Write;
use std::process::{Command, Stdio};

use crate::diag;
use crate::json::{parse_json, to_json_string, Json};

/// Default maximum number of repair rounds (`--repair-rounds`).
pub const DEFAULT_REPAIR_ROUNDS: usize = 2;

/// Short summary of the supported subset for one frontend, sent to the model.
pub fn supported_features(lang: &str) -> Vec<&'static str> {
    match lang {
        "js" => vec![
            "JavaScript subset: functions, arrows, closures, classes (extends, getters/setters), let/const/var, destructuring, spread",
            "control flow: if/else, for, while, do..while, for..of, for..in, switch, try/catch/finally, throw",
            "values: f64 numbers, strings, booleans, null/undefined, arrays, objects (Rc<RefCell>), console.log, Math/Array/String/Object/JSON/Number",
            "no async/await, generators, regex, Date or external modules",
        ],
        "ts" => vec![
            "TypeScript subset: the JavaScript subset with types erased",
            "type annotations, interfaces, type aliases, generics, simple enums, modifiers, optional parameters, as/!",
            "no namespaces, decorators, overloads or ambient declarations",
        ],
        "go" => vec![
            "Go subset: package main, imports fmt/strings/strconv/math/sort/slices/os/errors",
            "func with multiple returns and error values, structs with methods, defer, slices, maps, conversions",
            "control flow: if, for (three-clause/condition/range), switch, break/continue/return",
            "fmt.Println/Printf/Sprintf, strconv, strings, math, sort, slices, os.Args/os.Exit",
            "no goroutines, channels, interfaces, function literals, iota or select",
        ],
        _ => vec![
            "Python subset: functions (defaults, *args, **kwargs, keyword-only), classes (single inheritance, @staticmethod/@property/@dataclass), lambdas, comprehensions",
            "control flow: if/elif/else, for/while, break/continue, match/case, try/except/else/finally, raise, assert, with open",
            "data: i64 checked ints, float, bool, str, list, dict, set, tuple; f-strings, slicing, simple yield",
            "stdlib: math, random, datetime, collections, json, re, sys, os, os.path, itertools, functools, pathlib, csv, time, statistics, string, hashlib, base64, dataclasses, argparse",
            "no input(), async/await, big ints, custom decorators, external libraries (numpy/torch), network",
        ],
    }
}

/// Build one structured diagnostic object `{code, line, column, message, help}`.
pub fn diagnostic_json(raw_error: &str, source: &str, file: &str) -> Json {
    let d = diag::from_error(raw_error, source, file);
    Json::Obj(vec![
        ("code".to_string(), Json::Str(d.code)),
        ("line".to_string(), Json::Num(d.line as f64)),
        ("column".to_string(), Json::Num(d.column as f64)),
        ("message".to_string(), Json::Str(d.message)),
        (
            "help".to_string(),
            match d.help {
                Some(h) => Json::Str(h),
                None => Json::Null,
            },
        ),
    ])
}

/// Build the JSON repair request:
/// `{file, language, source, errors: [{code,line,column,message,help}], supported: [...]}`.
pub fn build_payload(source: &str, file: &str, lang: &str, errors: &[String]) -> String {
    let errs = Json::Arr(
        errors
            .iter()
            .map(|e| diagnostic_json(e, source, file))
            .collect(),
    );
    let supported = Json::Arr(
        supported_features(lang)
            .into_iter()
            .map(|s| Json::Str(s.to_string()))
            .collect(),
    );
    let obj = Json::Obj(vec![
        ("file".to_string(), Json::Str(file.to_string())),
        ("language".to_string(), Json::Str(lang.to_string())),
        ("source".to_string(), Json::Str(source.to_string())),
        ("errors".to_string(), errs),
        ("supported".to_string(), supported),
    ]);
    to_json_string(&obj)
}

/// Convert source in one of the four frontends, returning all diagnostics.
pub fn convert_source(
    source: &str,
    lang: &str,
    path: Option<&str>,
    filename: &str,
) -> Result<String, Vec<String>> {
    match lang {
        "js" => crate::js::convert_opts(source, filename),
        "ts" => crate::js::convert_ts_opts(source, filename),
        "go" => crate::go::convert_opts(source, filename),
        _ => {
            let opts = crate::Options::default();
            let label = path.unwrap_or(filename);
            crate::convert_file_opts(source, std::path::Path::new(label), &opts)
        }
    }
}

/// Parse a repair command's stdout: JSON `{"source": "..."}` or raw source text.
pub fn parse_revised_source(stdout: &str) -> Result<String, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("repair command produced empty output".to_string());
    }
    match parse_json(trimmed) {
        Ok(v) => match v.get("source").and_then(|s| s.as_str()) {
            Some(src) => Ok(src.to_string()),
            None => Err(
                "repair command output was JSON without a string \"source\" field".to_string(),
            ),
        },
        Err(_) => Ok(stdout.to_string()),
    }
}

/// Run the external repair command with `payload` on stdin and return its stdout.
/// Commands without whitespace are executed directly; others go through `sh -c`
/// (`cmd /C` on Windows).
pub fn run_repair_command(cmd: &str, payload: &str) -> Result<String, String> {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return Err("repair command is empty".to_string());
    }
    let mut command = if !cmd.chars().any(|c| c.is_whitespace()) {
        Command::new(cmd)
    } else if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(cmd);
        c
    } else {
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd);
        c
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run repair command '{}': {}", cmd, e))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes());
        drop(stdin);
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("cannot wait for repair command '{}': {}", cmd, e))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let trimmed: String = stderr.trim().chars().take(400).collect();
        return Err(match out.status.code() {
            Some(c) if trimmed.is_empty() => format!("repair command exited with status {}", c),
            Some(c) => format!("repair command exited with status {}: {}", c, trimmed),
            None if trimmed.is_empty() => "repair command was terminated".to_string(),
            None => format!("repair command was terminated: {}", trimmed),
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Outcome of [`convert_with_repair`].
pub struct RepairOutcome {
    /// Generated Rust when conversion (or a repaired retry) succeeded.
    pub rust: Option<String>,
    /// Latest conversion diagnostics (empty on success).
    pub errors: Vec<String>,
    /// Why the repair command stopped the loop (failed, empty or invalid output).
    pub repair_error: Option<String>,
    /// Number of repair rounds actually run (0 when no repair was attempted).
    pub rounds_used: usize,
}

/// Run `convert`; on failure with a repair command set, pipe the JSON payload
/// to it and retry with the revised source up to `max_rounds` times.
/// `report_errors` is called with the source and diagnostics of every failed
/// attempt, so each round's diagnostics are reported.
pub fn convert_with_repair<F, R>(
    source: &str,
    file: &str,
    lang: &str,
    repair_cmd: Option<&str>,
    max_rounds: usize,
    mut convert: F,
    mut report_errors: R,
) -> RepairOutcome
where
    F: FnMut(&str) -> Result<String, Vec<String>>,
    R: FnMut(&str, &[String]),
{
    let mut current = source.to_string();
    let mut errors = match convert(&current) {
        Ok(rust) => {
            return RepairOutcome {
                rust: Some(rust),
                errors: Vec::new(),
                repair_error: None,
                rounds_used: 0,
            }
        }
        Err(e) => e,
    };
    let cmd = match repair_cmd.map(|c| c.trim()).filter(|c| !c.is_empty()) {
        Some(c) => c,
        None => {
            report_errors(&current, &errors);
            return RepairOutcome {
                rust: None,
                errors,
                repair_error: None,
                rounds_used: 0,
            };
        }
    };
    let mut round = 0usize;
    while round < max_rounds {
        round += 1;
        report_errors(&current, &errors);
        let payload = build_payload(&current, file, lang, &errors);
        match run_repair_command(cmd, &payload) {
            Ok(stdout) => match parse_revised_source(&stdout) {
                Ok(revised) => {
                    current = revised;
                    match convert(&current) {
                        Ok(rust) => {
                            return RepairOutcome {
                                rust: Some(rust),
                                errors: Vec::new(),
                                repair_error: None,
                                rounds_used: round,
                            }
                        }
                        Err(e) => {
                            errors = e;
                        }
                    }
                }
                Err(e) => {
                    return RepairOutcome {
                        rust: None,
                        errors,
                        repair_error: Some(e),
                        rounds_used: round,
                    }
                }
            },
            Err(e) => {
                return RepairOutcome {
                    rust: None,
                    errors,
                    repair_error: Some(e),
                    rounds_used: round,
                }
            }
        }
    }
    report_errors(&current, &errors);
    RepairOutcome {
        rust: None,
        errors,
        repair_error: None,
        rounds_used: max_rounds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_has_required_fields() {
        let p = build_payload(
            "x = nope\n",
            "a.py",
            "py",
            &["line 1:5: unknown variable 'nope'".to_string()],
        );
        let v = parse_json(&p).expect("payload parses");
        assert_eq!(v.get("file").and_then(|x| x.as_str()), Some("a.py"));
        assert_eq!(v.get("language").and_then(|x| x.as_str()), Some("py"));
        assert_eq!(
            v.get("source").and_then(|x| x.as_str()),
            Some("x = nope\n")
        );
        match v.get("errors") {
            Some(Json::Arr(items)) => {
                assert_eq!(items.len(), 1);
                for key in ["code", "line", "column", "message", "help"] {
                    assert!(items[0].get(key).is_some(), "missing error field {}", key);
                }
            }
            other => panic!("expected errors array, got {:?}", other),
        }
        match v.get("supported") {
            Some(Json::Arr(items)) => assert!(!items.is_empty()),
            other => panic!("expected supported array, got {:?}", other),
        }
    }

    #[test]
    fn parses_json_and_raw_output() {
        assert_eq!(
            parse_revised_source("{\"source\":\"x = 1\\n\"}").unwrap(),
            "x = 1\n"
        );
        assert_eq!(parse_revised_source("x = 1\n").unwrap(), "x = 1\n");
        assert!(parse_revised_source("{\"nope\": 1}").is_err());
        assert!(parse_revised_source("   ").is_err());
    }

    #[test]
    fn repair_loop_retries_and_respects_limit() {
        use std::cell::RefCell;
        let calls = RefCell::new(0usize);
        let reported = RefCell::new(0usize);
        let mut convert = |src: &str| -> Result<String, Vec<String>> {
            *calls.borrow_mut() += 1;
            if src.contains("BROKEN") {
                Err(vec!["line 1:1: unknown variable 'BROKEN'".to_string()])
            } else {
                Ok("fn main() {}".to_string())
            }
        };
        // No repair command: one attempt, all errors reported.
        let out = convert_with_repair("x = BROKEN\n", "a.py", "py", None, 2, &mut convert, |_s, es| {
            *reported.borrow_mut() += es.len();
        });
        assert!(out.rust.is_none());
        assert_eq!(out.rounds_used, 0);
        assert_eq!(*reported.borrow(), 1);
        assert_eq!(*calls.borrow(), 1);
    }
}
