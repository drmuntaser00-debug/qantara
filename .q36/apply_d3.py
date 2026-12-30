exec(open(".q36/apply_d2.py", encoding="utf-8").read())

with open("src/project_links.rs", "r", encoding="utf-8") as f:
    pl = f.read()

old1 = r'''pub fn js_make_runtime(prefix: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + 64);
    for line in prefix.split_inclusive('\n') {'''
new1 = r'''pub fn js_make_runtime(prefix: &str) -> String {
    let mut base = prefix.replace("__js_dispatch(", "js_dispatch_call(");
    base.push_str("\nthread_local! {\n    static JS_DISPATCH: std::cell::Cell<Option<fn(usize, &[(String, EnvEntry)], &[JsVal]) -> JsVal>> = std::cell::Cell::new(None);\n}\n\npub fn js_set_dispatch(f: fn(usize, &[(String, EnvEntry)], &[JsVal]) -> JsVal) {\n    JS_DISPATCH.with(|c| c.set(Some(f)));\n}\n\nfn js_dispatch_call(id: usize, env: &[(String, EnvEntry)], args: &[JsVal]) -> JsVal {\n    JS_DISPATCH.with(|c| match c.get() {\n        Some(f) => f(id, env, args),\n        None => JsVal::Undef,\n    })\n}\n");
    let mut out = String::with_capacity(base.len() + 64);
    for line in base.split_inclusive('\n') {'''
if old1 in pl:
    pl = pl.replace(old1, new1, 1)

old2 = r'''    let mut cur = out;
    for rw in rewrites {'''
new2 = r'''    let mut cur = out.replace(
        "pub fn __qantara_entry() {\n",
        "pub fn __qantara_entry() {\n    js_set_dispatch(__js_dispatch);\n",
    );
    for rw in rewrites {'''
if old2 in pl:
    pl = pl.replace(old2, new2, 1)

with open("src/project_links.rs", "w", encoding="utf-8") as f:
    f.write(pl)
print("APPLIED_D3")
