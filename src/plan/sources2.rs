//! Rust source templates for the HTTP server, JSON and REST API modules.

pub const SERVER_RS: &str = r##"use crate::store::Store;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

pub struct Request {
    pub method: String,
    pub path: String,
    pub body: String,
    pub headers: Vec<(String, String)>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        let wanted = name.to_ascii_lowercase();
        for (k, v) in &self.headers {
            if k == &wanted {
                return Some(v.as_str());
            }
        }
        None
    }
}

pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: String,
}

impl Response {
    pub fn new(status: u16, content_type: &str, body: String) -> Response {
        Response {
            status,
            content_type: content_type.to_string(),
            body,
        }
    }

    pub fn ok(body: String) -> Response {
        Response::new(200, "text/plain; charset=utf-8", body)
    }

    pub fn json(body: String) -> Response {
        Response::new(200, "application/json", body)
    }

    pub fn bad_request(msg: &str) -> Response {
        Response::new(400, "text/plain; charset=utf-8", msg.to_string())
    }

    pub fn not_found() -> Response {
        Response::new(404, "text/plain; charset=utf-8", "not found".to_string())
    }

    pub fn method_not_allowed() -> Response {
        Response::new(405, "text/plain; charset=utf-8", "method not allowed".to_string())
    }
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => {
                out.push('\\');
                out.push('"');
            }
            '\\' => {
                out.push('\\');
                out.push('\\');
            }
            '\n' => {
                out.push('\\');
                out.push('n');
            }
            '\r' => {
                out.push('\\');
                out.push('r');
            }
            '\t' => {
                out.push('\\');
                out.push('t');
            }
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            other => out.push(other),
        }
    }
    out
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    let mut i = 0usize;
    while i + needle.len() <= haystack.len() {
        if &haystack[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 1024];
    let mut header_end = 0usize;
    let mut found = false;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
                    header_end = pos + 4;
                    found = true;
                    break;
                }
                if buf.len() > 64 * 1024 {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
    if !found {
        return None;
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = match lines.next() {
        Some(l) => l,
        None => return None,
    };
    let mut parts = request_line.split_whitespace();
    let method = match parts.next() {
        Some(m) => m.to_string(),
        None => return None,
    };
    let raw_path = match parts.next() {
        Some(p) => p.to_string(),
        None => return None,
    };
    let path = raw_path.split('?').next().unwrap_or("").to_string();
    let mut content_length: usize = 0;
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if let Some(idx) = line.find(':') {
            let name = line[..idx].trim().to_ascii_lowercase();
            let value = line[idx + 1..].trim().to_string();
            if name == "content-length" {
                content_length = value.trim().parse::<usize>().unwrap_or(0);
            }
            headers.push((name, value));
        }
    }
    let mut body_bytes: Vec<u8> = buf[header_end..].to_vec();
    while body_bytes.len() < content_length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body_bytes.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    if body_bytes.len() > content_length {
        body_bytes.truncate(content_length);
    }
    let body = String::from_utf8_lossy(&body_bytes).to_string();
    Some(Request {
        method,
        path,
        body,
        headers,
    })
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        500 => "Internal Server Error",
        _ => "OK",
    }
}

fn write_response(stream: &mut TcpStream, response: &Response) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        reason_phrase(response.status),
        response.content_type,
        response.body.as_bytes().len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(response.body.as_bytes())?;
    stream.flush()
}

pub fn items_json(store: &Store) -> String {
    let mut out = String::from("[");
    let items = store.list();
    for (i, (id, value)) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"id\":\"");
        out.push_str(&json_escape(id));
        out.push_str("\",\"value\":\"");
        out.push_str(&json_escape(value));
        out.push_str("\"}");
    }
    out.push(']');
    out
}

pub fn handle(req: &Request, store: &mut Store) -> Response {
    let path = req.path.as_str();
    let method = req.method.as_str();
    if path == "/health" && method == "GET" {
        return Response::json("{\"status\":\"ok\"}".to_string());
    }
    if path == "/items" {
        match method {
            "GET" => return Response::json(items_json(store)),
            "POST" => {
                let value = req.body.trim();
                if value.is_empty() {
                    return Response::bad_request("empty body");
                }
                let id = store.insert(value);
                let body = format!(
                    "{{\"id\":\"{}\",\"value\":\"{}\"}}",
                    json_escape(&id),
                    json_escape(value)
                );
                return Response::new(201, "application/json", body);
            }
            _ => return Response::method_not_allowed(),
        }
    }
    if let Some(rest) = path.strip_prefix("/items/") {
        let id = rest.trim_matches('/');
        if id.is_empty() {
            return Response::not_found();
        }
        match method {
            "GET" => match store.get(id) {
                Some(value) => {
                    return Response::json(format!(
                        "{{\"id\":\"{}\",\"value\":\"{}\"}}",
                        json_escape(id),
                        json_escape(&value)
                    ))
                }
                None => return Response::not_found(),
            },
            "PUT" => {
                let value = req.body.trim();
                if store.update(id, value) {
                    return Response::json(format!(
                        "{{\"id\":\"{}\",\"value\":\"{}\"}}",
                        json_escape(id),
                        json_escape(value)
                    ));
                }
                return Response::not_found();
            }
            "DELETE" => {
                if store.remove(id) {
                    return Response::json("{\"deleted\":true}".to_string());
                }
                return Response::not_found();
            }
            _ => return Response::method_not_allowed(),
        }
    }
    Response::not_found()
}

pub fn serve<F>(addr: &str, mut handler: F) -> std::io::Result<()>
where
    F: FnMut(&Request) -> Response,
{
    let listener = TcpListener::bind(addr)?;
    println!("listening on http://{}", listener.local_addr()?);
    for stream in listener.incoming() {
        match stream {
            Ok(mut s) => {
                if let Some(req) = read_request(&mut s) {
                    let response = handler(&req);
                    let _ = write_response(&mut s, &response);
                }
            }
            Err(_) => continue,
        }
    }
    Ok(())
}

pub fn serve_store(addr: &str, path: &str) -> std::io::Result<()> {
    let mut store = Store::open(path);
    serve(addr, |req| handle(req, &mut store))
}
"##;

pub const JSON_RS: &str = r##"use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(map) => map.get(key),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn stringify(&self) -> String {
        let mut out = String::new();
        self.write_to(&mut out);
        out
    }

    fn write_to(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Num(n) => {
                if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 {
                    out.push_str(&format!("{}", *n as i64));
                } else {
                    out.push_str(&format!("{}", n));
                }
            }
            Json::Str(s) => {
                out.push('"');
                out.push_str(&escape(s));
                out.push('"');
            }
            Json::Arr(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_to(out);
                }
                out.push(']');
            }
            Json::Obj(map) => {
                out.push('{');
                for (i, (key, value)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push('"');
                    out.push_str(&escape(key));
                    out.push_str("\":");
                    value.write_to(out);
                }
                out.push('}');
            }
        }
    }
}

pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => {
                out.push('\\');
                out.push('"');
            }
            '\\' => {
                out.push('\\');
                out.push('\\');
            }
            '\n' => {
                out.push('\\');
                out.push('n');
            }
            '\r' => {
                out.push('\\');
                out.push('r');
            }
            '\t' => {
                out.push('\\');
                out.push('t');
            }
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            other => out.push(other),
        }
    }
    out
}

pub fn parse(input: &str) -> Result<Json, String> {
    let chars: Vec<char> = input.chars().collect();
    let mut parser = JsonParser { chars, pos: 0 };
    parser.skip_ws();
    let value = parser.value()?;
    parser.skip_ws();
    if parser.pos != parser.chars.len() {
        return Err("trailing characters after JSON value".to_string());
    }
    Ok(value)
}

struct JsonParser {
    chars: Vec<char>,
    pos: usize,
}

impl JsonParser {
    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected '{}'", c))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"') => self.string().map(Json::Str),
            Some('t') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some('f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some('n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
            Some(c) => Err(format!("unexpected character '{}'", c)),
            None => Err("unexpected end of input".to_string()),
        }
    }

    fn literal(&mut self, word: &str) -> Result<(), String> {
        for c in word.chars() {
            if self.bump() != Some(c) {
                return Err(format!("expected '{}'", word));
            }
        }
        Ok(())
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.pos += 1;
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '.' || c == 'e' || c == 'E' || c == '+' || c == '-' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let text: String = self.chars[start..self.pos].iter().copied().collect();
        text.parse::<f64>()
            .map(Json::Num)
            .map_err(|_| format!("bad number '{}'", text))
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err("unterminated string".to_string()),
                Some('"') => return Ok(out),
                Some('\\') => match self.bump() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('/') => out.push('/'),
                    Some('u') => {
                        let mut hex = String::new();
                        for _ in 0..4 {
                            match self.bump() {
                                Some(h) => hex.push(h),
                                None => return Err("bad \\u escape".to_string()),
                            }
                        }
                        let code = u32::from_str_radix(&hex, 16)
                            .map_err(|_| "bad \\u escape".to_string())?;
                        match char::from_u32(code) {
                            Some(ch) => out.push(ch),
                            None => out.push('?'),
                        }
                    }
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => return Err("unterminated string".to_string()),
                },
                Some(c) => out.push(c),
            }
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.expect('[')?;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                }
                Some(']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err("expected ',' or ']'".to_string()),
            }
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.expect('{')?;
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Json::Obj(map));
        }
        loop {
            self.skip_ws();
            let key = self.string()?;
            self.skip_ws();
            self.expect(':')?;
            let value = self.value()?;
            map.insert(key, value);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                }
                Some('}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(map));
                }
                _ => return Err("expected ',' or '}'".to_string()),
            }
        }
    }
}
"##;

pub const API_RS: &str = r##"use crate::json::{self, Json};
use crate::server::{Request, Response};
use crate::store::Store;
use std::collections::BTreeMap;

fn parse_value(body: &str) -> Result<String, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err("empty body".to_string());
    }
    if trimmed.starts_with('{') {
        let value = json::parse(trimmed).map_err(|e| format!("invalid JSON: {}", e))?;
        if let Some(s) = value.get("value").and_then(|x| x.as_str()) {
            return Ok(s.to_string());
        }
        if let Some(s) = value.get("name").and_then(|x| x.as_str()) {
            return Ok(s.to_string());
        }
        if let Some(s) = value.get("title").and_then(|x| x.as_str()) {
            return Ok(s.to_string());
        }
        return Err("JSON object needs a string field 'value', 'name' or 'title'".to_string());
    }
    if trimmed.starts_with('"') {
        return match json::parse(trimmed) {
            Ok(Json::Str(s)) => Ok(s),
            Ok(_) => Err("expected a JSON string".to_string()),
            Err(e) => Err(format!("invalid JSON: {}", e)),
        };
    }
    Ok(trimmed.to_string())
}

fn item_json(id: &str, value: &str) -> String {
    let mut obj = BTreeMap::new();
    obj.insert("id".to_string(), Json::Str(id.to_string()));
    obj.insert("value".to_string(), Json::Str(value.to_string()));
    Json::Obj(obj).stringify()
}

fn items_response(store: &Store) -> Response {
    let mut items = Vec::new();
    for (id, value) in store.list() {
        let mut obj = BTreeMap::new();
        obj.insert("id".to_string(), Json::Str(id));
        obj.insert("value".to_string(), Json::Str(value));
        items.push(Json::Obj(obj));
    }
    Response::json(Json::Arr(items).stringify())
}

pub fn handle(req: &Request, store: &mut Store) -> Response {
    let method = req.method.as_str();
    let path = req.path.as_str();
    if path == "/api/health" && method == "GET" {
        return Response::json("{\"status\":\"ok\"}".to_string());
    }
    if path == "/api/items" {
        match method {
            "GET" => return items_response(store),
            "POST" => {
                let value = match parse_value(&req.body) {
                    Ok(v) => v,
                    Err(e) => return Response::bad_request(&e),
                };
                let id = store.insert(&value);
                return Response::new(201, "application/json", item_json(&id, &value));
            }
            _ => return Response::method_not_allowed(),
        }
    }
    if let Some(rest) = path.strip_prefix("/api/items/") {
        let id = rest.trim_matches('/');
        if id.is_empty() {
            return Response::not_found();
        }
        match method {
            "GET" => match store.get(id) {
                Some(value) => return Response::json(item_json(id, &value)),
                None => return Response::not_found(),
            },
            "PUT" => {
                let value = match parse_value(&req.body) {
                    Ok(v) => v,
                    Err(e) => return Response::bad_request(&e),
                };
                if store.update(id, &value) {
                    return Response::json(item_json(id, &value));
                }
                return Response::not_found();
            }
            "DELETE" => {
                if store.remove(id) {
                    return Response::json("{\"deleted\":true}".to_string());
                }
                return Response::not_found();
            }
            _ => return Response::method_not_allowed(),
        }
    }
    Response::not_found()
}
"##;

pub const API_AUTH_RS: &str = r##"use crate::auth::Auth;
use crate::json::{self, Json};
use crate::server::{Request, Response};
use crate::store::Store;
use std::collections::BTreeMap;

fn json_field(body: &str, name: &str) -> Result<String, String> {
    let value = json::parse(body.trim()).map_err(|e| format!("invalid JSON: {}", e))?;
    value
        .get(name)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("missing string field '{}'", name))
}

fn parse_value(body: &str) -> Result<String, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err("empty body".to_string());
    }
    if trimmed.starts_with('{') {
        let value = json::parse(trimmed).map_err(|e| format!("invalid JSON: {}", e))?;
        if let Some(s) = value.get("value").and_then(|x| x.as_str()) {
            return Ok(s.to_string());
        }
        if let Some(s) = value.get("name").and_then(|x| x.as_str()) {
            return Ok(s.to_string());
        }
        if let Some(s) = value.get("title").and_then(|x| x.as_str()) {
            return Ok(s.to_string());
        }
        return Err("JSON object needs a string field 'value', 'name' or 'title'".to_string());
    }
    if trimmed.starts_with('"') {
        return match json::parse(trimmed) {
            Ok(Json::Str(s)) => Ok(s),
            Ok(_) => Err("expected a JSON string".to_string()),
            Err(e) => Err(format!("invalid JSON: {}", e)),
        };
    }
    Ok(trimmed.to_string())
}

fn item_json(id: &str, value: &str) -> String {
    let mut obj = BTreeMap::new();
    obj.insert("id".to_string(), Json::Str(id.to_string()));
    obj.insert("value".to_string(), Json::Str(value.to_string()));
    Json::Obj(obj).stringify()
}

fn items_response(store: &Store) -> Response {
    let mut items = Vec::new();
    for (id, value) in store.list() {
        let mut obj = BTreeMap::new();
        obj.insert("id".to_string(), Json::Str(id));
        obj.insert("value".to_string(), Json::Str(value));
        items.push(Json::Obj(obj));
    }
    Response::json(Json::Arr(items).stringify())
}

pub fn handle(req: &Request, store: &mut Store, auth: &mut Auth) -> Response {
    let method = req.method.as_str();
    let path = req.path.as_str();
    if path == "/api/health" && method == "GET" {
        return Response::json("{\"status\":\"ok\"}".to_string());
    }
    if path == "/api/register" && method == "POST" {
        let user = match json_field(&req.body, "user") {
            Ok(v) => v,
            Err(e) => return Response::bad_request(&e),
        };
        let password = match json_field(&req.body, "password") {
            Ok(v) => v,
            Err(e) => return Response::bad_request(&e),
        };
        if !auth.register(&user, &password) {
            return Response::new(
                409,
                "application/json",
                "{\"error\":\"user already exists or invalid\"}".to_string(),
            );
        }
        return Response::new(201, "application/json", "{\"registered\":true}".to_string());
    }
    if path == "/api/login" && method == "POST" {
        let user = match json_field(&req.body, "user") {
            Ok(v) => v,
            Err(e) => return Response::bad_request(&e),
        };
        let password = match json_field(&req.body, "password") {
            Ok(v) => v,
            Err(e) => return Response::bad_request(&e),
        };
        return match auth.login(&user, &password) {
            Some(token) => {
                let mut obj = BTreeMap::new();
                obj.insert("token".to_string(), Json::Str(token));
                Response::json(Json::Obj(obj).stringify())
            }
            None => Response::new(
                401,
                "application/json",
                "{\"error\":\"invalid credentials\"}".to_string(),
            ),
        };
    }
    let token = match req.header("authorization") {
        Some(h) => {
            let trimmed = h.trim();
            if let Some(rest) = trimmed.strip_prefix("Bearer ") {
                Some(rest.trim().to_string())
            } else if let Some(rest) = trimmed.strip_prefix("bearer ") {
                Some(rest.trim().to_string())
            } else {
                None
            }
        }
        None => None,
    };
    let authorized = match token {
        Some(t) => auth.check(&t).is_some(),
        None => false,
    };
    if !authorized {
        return Response::new(
            401,
            "application/json",
            "{\"error\":\"unauthorized\"}".to_string(),
        );
    }
    if path == "/api/items" {
        match method {
            "GET" => return items_response(store),
            "POST" => {
                let value = match parse_value(&req.body) {
                    Ok(v) => v,
                    Err(e) => return Response::bad_request(&e),
                };
                let id = store.insert(&value);
                return Response::new(201, "application/json", item_json(&id, &value));
            }
            _ => return Response::method_not_allowed(),
        }
    }
    if let Some(rest) = path.strip_prefix("/api/items/") {
        let id = rest.trim_matches('/');
        if id.is_empty() {
            return Response::not_found();
        }
        match method {
            "GET" => match store.get(id) {
                Some(value) => return Response::json(item_json(id, &value)),
                None => return Response::not_found(),
            },
            "PUT" => {
                let value = match parse_value(&req.body) {
                    Ok(v) => v,
                    Err(e) => return Response::bad_request(&e),
                };
                if store.update(id, &value) {
                    return Response::json(item_json(id, &value));
                }
                return Response::not_found();
            }
            "DELETE" => {
                if store.remove(id) {
                    return Response::json("{\"deleted\":true}".to_string());
                }
                return Response::not_found();
            }
            _ => return Response::method_not_allowed(),
        }
    }
    Response::not_found()
}
"##;
