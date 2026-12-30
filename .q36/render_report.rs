fn render_report(
    root_label: &str,
    entries: &[FileEntry],
    links: &[crate::project_links::LinkEntry],
    converted: usize,
    skipped: usize,
    errors: usize,
    by_lang: &BTreeMap<&'static str, usize>,
) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str(&format!("  \"root\": \"{}\",\n", json_escape(root_label)));
    s.push_str("  \"files\": [\n");
    for (i, e) in entries.iter().enumerate() {
        s.push_str("    {\n");
        s.push_str(&format!("      \"path\": \"{}\",\n", json_escape(&e.path)));
        s.push_str(&format!("      \"lang\": \"{}\",\n", json_escape(&e.lang)));
        s.push_str(&format!("      \"status\": \"{}\",\n", json_escape(&e.status)));
        match &e.rust_module {
            Some(m) => s.push_str(&format!(
                "      \"rust_module\": \"{}\",\n",
                json_escape(m)
            )),
            None => s.push_str("      \"rust_module\": null,\n"),
        }
        match &e.reason {
            Some(r) => s.push_str(&format!("      \"reason\": \"{}\"\n", json_escape(r))),
            None => s.push_str("      \"reason\": null\n"),
        }
        s.push_str("    }");
        if i + 1 < entries.len() {
            s.push(',');
        }
        s.push('\n');
    }
    s.push_str("  ],\n");
    s.push_str("  \"links\": [\n");
    for (i, l) in links.iter().enumerate() {
        s.push_str("    {\n");
        s.push_str(&format!(
            "      \"from_file\": \"{}\",\n",
            json_escape(&l.from_file)
        ));
        s.push_str(&format!(
            "      \"to_file\": \"{}\",\n",
            json_escape(&l.to_file)
        ));
        s.push_str(&format!(
            "      \"symbol\": \"{}\",\n",
            json_escape(&l.symbol)
        ));
        s.push_str(&format!(
            "      \"status\": \"{}\",\n",
            json_escape(&l.status)
        ));
        match &l.reason {
            Some(r) => s.push_str(&format!("      \"reason\": \"{}\"\n", json_escape(r))),
            None => s.push_str("      \"reason\": null\n"),
        }
        s.push_str("    }");
        if i + 1 < links.len() {
            s.push(',');
        }
        s.push('\n');
    }
    s.push_str("  ],\n");
    s.push_str("  \"summary\": {\n");
    s.push_str(&format!("    \"total\": {},\n", entries.len()));
    s.push_str(&format!("    \"converted\": {},\n", converted));
    s.push_str(&format!("    \"skipped\": {},\n", skipped));
    s.push_str(&format!("    \"error\": {},\n", errors));
    let mut parts: Vec<String> = Vec::new();
    for (k, v) in by_lang {
        parts.push(format!("\"{}\": {}", k, v));
    }
    s.push_str(&format!("    \"by_lang\": {{{}}}\n", parts.join(", ")));
    s.push_str("  }\n");
    s.push_str("}\n");
    s
}
