// Runtime shims for third-party Python libraries (v0.39.0).
// Selected only when the generated program actually uses them.

pub(crate) const R_REQUESTS: &str = r##"
#[derive(Clone)]
struct QResp { status: i64, text: String, headers: HashMap<String, String> }

struct QSession { headers: HashMap<String, String> }

fn __qreq_session() -> Rc<RefCell<QSession>> {
    Rc::new(RefCell::new(QSession { headers: HashMap::new() }))
}

fn __qreq_map_from_json<T: QToJson>(v: &T) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    if let QJson::Dict(pairs) = v.qtojson() {
        for (k, val) in pairs {
            let sv = match val {
                QJson::Str(s) => s,
                QJson::Null => String::new(),
                QJson::Bool(b) => if b { "true".to_string() } else { "false".to_string() },
                QJson::Int(i) => format!("{}", i),
                QJson::Float(f) => __qf(f),
                other => __qjson_ser(&other),
            };
            out.insert(k, sv);
        }
    }
    out
}

fn __qreq_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b;
        if c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c == b'.' || c == b'~' {
            out.push(c as char);
        } else if c == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", c));
        }
    }
    out
}

fn __qreq_add_query(url: &str, params: HashMap<String, String>) -> String {
    if params.is_empty() { return url.to_string(); }
    let mut keys: Vec<String> = params.keys().cloned().collect();
    keys.sort();
    let mut out = url.to_string();
    let mut sep = if out.contains('?') {
        if out.ends_with('?') || out.ends_with('&') { "" } else { "&" }
    } else {
        "?"
    };
    for k in keys {
        let v = params.get(&k).cloned().unwrap_or_default();
        out.push_str(sep);
        out.push_str(&__qreq_encode(&k));
        out.push('=');
        out.push_str(&__qreq_encode(&v));
        sep = "&";
    }
    out
}

fn __qreq_form<T: QToJson>(v: &T) -> String {
    let m = __qreq_map_from_json(v);
    let mut keys: Vec<String> = m.keys().cloned().collect();
    keys.sort();
    let mut parts: Vec<String> = Vec::new();
    for k in keys {
        let v = m.get(&k).cloned().unwrap_or_default();
        parts.push(format!("{}={}", __qreq_encode(&k), __qreq_encode(&v)));
    }
    parts.join("&")
}

fn __qreq_do(method: &str, url: &str, headers: HashMap<String, String>, params: HashMap<String, String>, json: Option<String>, data: Option<String>, timeout: Option<i64>) -> QResp {
    let full = __qreq_add_query(url, params);
    let secs: u64 = match timeout { Some(t) if t > 0 => t as u64, _ => 30u64 };
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(secs))
        .build();
    let mut req = agent.request(method, &full);
    for (k, v) in &headers {
        req = req.set(k, v);
    }
    if json.is_some() {
        req = req.set("Content-Type", "application/json");
    }
    let body: String = match (&json, &data) {
        (Some(j), _) => j.clone(),
        (None, Some(d)) => d.clone(),
        _ => String::new(),
    };
    let resp = match req.send_string(&body) {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => __qraise("ConnectionError", format!("{}", e)),
    };
    let status = resp.status() as i64;
    let mut hdrs: HashMap<String, String> = HashMap::new();
    for name in resp.headers_names() {
        if let Some(v) = resp.header(&name) {
            hdrs.insert(name.to_ascii_lowercase(), v.to_string());
        }
    }
    let text = resp.into_string().unwrap_or_default();
    QResp { status, text, headers: hdrs }
}

fn __qreq_request(method: &str, url: &str, headers: HashMap<String, String>, params: HashMap<String, String>, json: Option<String>, data: Option<String>, timeout: Option<i64>) -> QResp {
    __qreq_do(method, url, headers, params, json, data, timeout)
}

fn __qreq_session_do(sess: &Rc<RefCell<QSession>>, method: &str, url: &str, headers: HashMap<String, String>, params: HashMap<String, String>, json: Option<String>, data: Option<String>, timeout: Option<i64>) -> QResp {
    let mut merged = sess.borrow().headers.clone();
    for (k, v) in headers {
        merged.insert(k, v);
    }
    __qreq_do(method, url, merged, params, json, data, timeout)
}
"##;

pub(crate) const R_RICH: &str = r##"
#[derive(Clone, Copy)]
struct QConsole;

fn __qrich_console() -> QConsole { QConsole }

fn __qrich_strip_markup(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '[' {
            let mut j = i + 1;
            let mut ok = false;
            while j < chars.len() && chars[j] != ']' && j - i < 32 {
                let c = chars[j];
                if !(c.is_ascii_alphanumeric() || c == '/' || c == ' ' || c == '=' || c == '#' || c == '_' || c == ',' || c == '.') {
                    break;
                }
                j += 1;
            }
            if j < chars.len() && chars[j] == ']' && j > i + 1 {
                let tag: String = chars[i + 1..j].iter().collect();
                let first = tag.chars().next().unwrap_or(' ');
                if first == '/' || first.is_ascii_alphabetic() {
                    ok = true;
                }
            }
            if ok { i = j + 1; continue; }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn __qrich_rule(title: &str) -> String {
    if title.is_empty() {
        "-".repeat(40)
    } else {
        format!("---- {} ----", title)
    }
}

#[derive(Clone)]
struct QRichTable { title: String, columns: Vec<String>, rows: Vec<Vec<String>> }

fn __qrich_table(title: &str) -> Rc<RefCell<QRichTable>> {
    Rc::new(RefCell::new(QRichTable { title: title.to_string(), columns: Vec::new(), rows: Vec::new() }))
}

impl QRichTable {
    fn add_column(&mut self, headers: Vec<String>) {
        for h in headers { self.columns.push(h); }
    }
    fn add_row(&mut self, cells: Vec<String>) {
        self.rows.push(cells);
    }
}

fn __qrich_pad(s: &str, w: usize) -> String {
    let len = s.chars().count();
    let mut out = s.to_string();
    let mut k = len;
    while k < w { out.push(' '); k += 1; }
    out
}

fn __qrich_render_table(t: &QRichTable) -> String {
    let mut ncols = t.columns.len();
    for row in &t.rows {
        if row.len() > ncols { ncols = row.len(); }
    }
    if ncols == 0 { return String::new(); }
    let mut widths: Vec<usize> = vec![0; ncols];
    for (i, h) in t.columns.iter().enumerate() {
        widths[i] = widths[i].max(h.chars().count());
    }
    for row in &t.rows {
        for (i, c) in row.iter().enumerate() {
            widths[i] = widths[i].max(c.chars().count());
        }
    }
    let mut lines: Vec<String> = Vec::new();
    if !t.title.is_empty() { lines.push(t.title.clone()); }
    if !t.columns.is_empty() {
        let mut cells: Vec<String> = Vec::new();
        for i in 0..ncols {
            let s = t.columns.get(i).cloned().unwrap_or_default();
            cells.push(__qrich_pad(&s, widths[i]));
        }
        lines.push(cells.join(" | "));
        let mut seps: Vec<String> = Vec::new();
        for i in 0..ncols { seps.push("-".repeat(widths[i])); }
        lines.push(seps.join("-+-"));
    }
    for row in &t.rows {
        let mut cells: Vec<String> = Vec::new();
        for i in 0..ncols {
            let s = row.get(i).cloned().unwrap_or_default();
            cells.push(__qrich_pad(&s, widths[i]));
        }
        lines.push(cells.join(" | "));
    }
    lines.join("\n")
}

fn __qrich_panel(body: &str, title: &str) -> String {
    let w = body.chars().count() + 2;
    let top = if title.is_empty() {
        format!("+{}+", "-".repeat(w))
    } else {
        format!("+ {} +", title)
    };
    format!("{}\n| {} |\n+{}+", top, body, "-".repeat(w))
}
"##;
