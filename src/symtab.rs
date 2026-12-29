//! Whole-project symbol table.
//!
//! Collects every local module of a project (the entry file plus all local
//! modules it imports, directly or transitively), records each top-level
//! definition (function, class, constant) with its module and line, and
//! resolves imports (`import pkg.mod`, `from pkg.mod import name`, aliases)
//! through one project-wide index. Cycles and duplicate definitions inside a
//! module are reported as clear diagnostics.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::ast::{Param, Stmt};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DefKind {
    Function,
    Class,
    Constant,
}

impl DefKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            DefKind::Function => "function",
            DefKind::Class => "class",
            DefKind::Constant => "constant",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Def {
    pub name: String,
    pub kind: DefKind,
    pub module: String,
    pub line: usize,
    pub col: usize,
    pub signature: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ImportRef {
    /// The name bound in the importing module (alias or original name).
    pub local: String,
    /// Logical module path this reference points at (e.g. `pkg.math_ops`).
    pub module: String,
    /// Canonical (flattened) module prefix (e.g. `pkg__math_ops`).
    pub canonical: String,
    /// True when the reference binds a module object (`import x`, `from pkg import sub`).
    pub is_module: bool,
    /// For `from mod import name`: the original imported name.
    pub orig_name: Option<String>,
}

#[derive(Debug, Clone)]
enum RawImport {
    Module {
        module: String,
        alias: Option<String>,
    },
    From {
        module: String,
        names: Vec<(String, Option<String>)>,
    },
}

#[derive(Debug, Clone)]
pub struct ModuleSymbols {
    pub path: String,
    pub canonical: String,
    pub file: PathBuf,
    pub defs: Vec<Def>,
    pub imports: Vec<ImportRef>,
    /// Local modules this module imports, in source order (edges of the import graph).
    pub edges: Vec<String>,
    raw_imports: Vec<RawImport>,
}

pub struct SymTab {
    pub modules: HashMap<String, ModuleSymbols>,
    /// Logical names that resolved to a local file (module.py or package/__init__.py).
    pub local_paths: HashSet<String>,
    /// Diagnostics found while building the table (duplicate definitions).
    pub diagnostics: Vec<String>,
}

pub fn canon_path(name: &str) -> String {
    name.replace('.', "__")
}

fn param_text(p: &Param) -> String {
    let mut s = String::new();
    if p.vararg {
        s.push('*');
    } else if p.varkw {
        s.push_str("**");
    }
    s.push_str(&p.name);
    if p.default.is_some() {
        s.push_str("=...");
    }
    s
}

fn find_line(src: &str, keyword: &str, name: &str) -> usize {
    find_line_from(src, keyword, name, 0)
}

fn find_line_from(src: &str, keyword: &str, name: &str, after_line: usize) -> usize {
    let needle = format!("{} {}", keyword, name);
    for (i, line) in src.lines().enumerate() {
        if i < after_line {
            continue;
        }
        if line.starts_with(&needle) {
            let rest = &line[needle.len()..];
            if rest.is_empty()
                || rest.starts_with('(')
                || rest.starts_with(':')
                || rest.starts_with(' ')
                || rest.starts_with('\t')
            {
                return i + 1;
            }
        }
    }
    0
}

fn find_assign_line(src: &str, name: &str) -> usize {
    for (i, line) in src.lines().enumerate() {
        let trimmed = line.trim_start();
        if line.len() == trimmed.len() {
            if let Some(rest) = trimmed.strip_prefix(name) {
                let r = rest.trim_start();
                if r.starts_with('=') || r.starts_with(':') {
                    return i + 1;
                }
            }
        }
    }
    0
}

impl SymTab {
    pub fn new() -> Self {
        SymTab {
            modules: HashMap::new(),
            local_paths: HashSet::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Record that `name` was checked against the filesystem and found locally.
    pub fn mark_local(&mut self, name: &str) {
        self.local_paths.insert(name.to_string());
    }

    pub fn has_module(&self, name: &str) -> bool {
        self.local_paths.contains(name)
    }

    /// Add a parsed module to the table, collecting its top-level definitions
    /// and raw import statements.
    pub fn add_module(&mut self, path: &str, file: PathBuf, src: &str, stmts: &[Stmt]) {
        let canonical = if path == "__main__" {
            "__main__".to_string()
        } else {
            canon_path(path)
        };
        let mut defs: Vec<Def> = Vec::new();
        let mut seen_types: HashMap<String, usize> = HashMap::new();
        let mut raw_imports: Vec<RawImport> = Vec::new();
        for s in stmts {
            match s {
                Stmt::FuncDef { name, params, .. } => {
                    let line = match seen_types.get(name) {
                        Some(prev) => find_line_from(src, "def", name, *prev),
                        None => find_line(src, "def", name),
                    };
                    if let Some(prev) = seen_types.get(name) {
                        self.diagnostics.push(format!(
                            "line {}: duplicate definition of '{}' in module '{}' (first defined on line {})",
                            line, name, path, prev
                        ));
                    } else {
                        seen_types.insert(name.clone(), line);
                    }
                    let sig = format!(
                        "def {}({})",
                        name,
                        params.iter().map(param_text).collect::<Vec<_>>().join(", ")
                    );
                    defs.push(Def {
                        name: name.clone(),
                        kind: DefKind::Function,
                        module: path.to_string(),
                        line,
                        col: 1,
                        signature: Some(sig),
                    });
                }
                Stmt::ClassDef { name, base, .. } => {
                    let line = match seen_types.get(name) {
                        Some(prev) => find_line_from(src, "class", name, *prev),
                        None => find_line(src, "class", name),
                    };
                    if let Some(prev) = seen_types.get(name) {
                        self.diagnostics.push(format!(
                            "line {}: duplicate definition of '{}' in module '{}' (first defined on line {})",
                            line, name, path, prev
                        ));
                    } else {
                        seen_types.insert(name.clone(), line);
                    }
                    let sig = match base {
                        Some(b) => format!("class {}({})", name, b),
                        None => format!("class {}", name),
                    };
                    defs.push(Def {
                        name: name.clone(),
                        kind: DefKind::Class,
                        module: path.to_string(),
                        line,
                        col: 1,
                        signature: Some(sig),
                    });
                }
                Stmt::Assign { name, .. } => {
                    let line = find_assign_line(src, name);
                    defs.push(Def {
                        name: name.clone(),
                        kind: DefKind::Constant,
                        module: path.to_string(),
                        line,
                        col: 1,
                        signature: None,
                    });
                }
                Stmt::AnnAssign { name, .. } => {
                    let line = find_assign_line(src, name);
                    defs.push(Def {
                        name: name.clone(),
                        kind: DefKind::Constant,
                        module: path.to_string(),
                        line,
                        col: 1,
                        signature: None,
                    });
                }
                Stmt::Import { module, alias } => raw_imports.push(RawImport::Module {
                    module: module.clone(),
                    alias: alias.clone(),
                }),
                Stmt::FromImport { module, names } => raw_imports.push(RawImport::From {
                    module: module.clone(),
                    names: names.clone(),
                }),
                _ => {}
            }
        }
        self.modules.insert(
            path.to_string(),
            ModuleSymbols {
                path: path.to_string(),
                canonical,
                file,
                defs,
                imports: Vec::new(),
                edges: Vec::new(),
                raw_imports,
            },
        );
    }

    /// Resolve every module's imports through the table. Must be called after
    /// all local modules were added and marked.
    pub fn resolve_imports(&mut self) {
        let names: Vec<String> = self.modules.keys().cloned().collect();
        for name in names {
            let raw = match self.modules.get(&name) {
                Some(m) => m.raw_imports.clone(),
                None => continue,
            };
            let mut imports: Vec<ImportRef> = Vec::new();
            let mut edges: Vec<String> = Vec::new();
            for r in &raw {
                match r {
                    RawImport::Module { module, alias } => {
                        if self.local_paths.contains(module) {
                            imports.push(ImportRef {
                                local: alias.clone().unwrap_or_else(|| module.clone()),
                                module: module.clone(),
                                canonical: canon_path(module),
                                is_module: true,
                                orig_name: None,
                            });
                            edges.push(module.clone());
                        }
                    }
                    RawImport::From { module, names: imported } => {
                        let is_pkg = self.local_paths.contains(module);
                        let mut sub_handled = false;
                        for (n, al) in imported {
                            let child = format!("{}.{}", module, n);
                            if self.local_paths.contains(&child) {
                                sub_handled = true;
                                imports.push(ImportRef {
                                    local: al.clone().unwrap_or_else(|| n.clone()),
                                    module: child.clone(),
                                    canonical: canon_path(&child),
                                    is_module: true,
                                    orig_name: None,
                                });
                                edges.push(child);
                            }
                        }
                        if sub_handled {
                            if is_pkg {
                                for (n, al) in imported {
                                    let child = format!("{}.{}", module, n);
                                    if !self.local_paths.contains(&child) {
                                        imports.push(ImportRef {
                                            local: al.clone().unwrap_or_else(|| n.clone()),
                                            module: module.clone(),
                                            canonical: canon_path(module),
                                            is_module: false,
                                            orig_name: Some(n.clone()),
                                        });
                                    }
                                }
                            }
                            continue;
                        }
                        if is_pkg {
                            for (n, al) in imported {
                                imports.push(ImportRef {
                                    local: al.clone().unwrap_or_else(|| n.clone()),
                                    module: module.clone(),
                                    canonical: canon_path(module),
                                    is_module: false,
                                    orig_name: Some(n.clone()),
                                });
                            }
                            edges.push(module.clone());
                        }
                    }
                }
            }
            if let Some(m) = self.modules.get_mut(&name) {
                m.imports = imports;
                m.edges = edges;
            }
        }
    }

    pub fn lookup(&self, module: &str, name: &str) -> Option<&Def> {
        let mut cur = module.to_string();
        let mut target = name.to_string();
        for _ in 0..16 {
            let m = self.modules.get(&cur)?;
            if let Some(d) = m.defs.iter().find(|d| d.name == target) {
                return Some(d);
            }
            let imp = m.imports.iter().find(|i| i.local == target)?;
            if imp.is_module {
                return None;
            }
            let orig = imp.orig_name.clone().unwrap_or_else(|| target.clone());
            cur = imp.module.clone();
            target = orig;
        }
        None
    }

    /// Detect circular local imports in the module graph.
    pub fn check_cycles(&self) -> Result<(), String> {
        let mut names: Vec<String> = self.modules.keys().cloned().collect();
        names.sort();
        let mut state: HashMap<String, u8> = HashMap::new();
        for n in &names {
            if state.get(n).copied().unwrap_or(0) == 0 {
                if let Some(cyc) = self.dfs_cycle(n, &mut state) {
                    return Err(format!("circular local import involving '{}'", cyc));
                }
            }
        }
        Ok(())
    }

    fn dfs_cycle(&self, name: &str, state: &mut HashMap<String, u8>) -> Option<String> {
        state.insert(name.to_string(), 1);
        if let Some(m) = self.modules.get(name) {
            for dep in &m.edges {
                if !self.modules.contains_key(dep) {
                    continue;
                }
                match state.get(dep).copied().unwrap_or(0) {
                    1 => return Some(dep.clone()),
                    0 => {
                        if let Some(c) = self.dfs_cycle(dep, state) {
                            return Some(c);
                        }
                    }
                    _ => {}
                }
            }
        }
        state.insert(name.to_string(), 2);
        None
    }

    pub fn total_defs(&self) -> usize {
        self.modules.values().map(|m| m.defs.len()).sum()
    }
}

impl Default for SymTab {
    fn default() -> Self {
        SymTab::new()
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer;
    use crate::parser::Parser;

    fn parse(src: &str) -> Vec<Stmt> {
        let (toks, lines) = lexer::tokenize_with_lines(src).unwrap();
        let mut p = Parser::with_lines(toks, lines);
        p.parse_module().unwrap()
    }

    #[test]
    fn resolves_defs_and_from_import_aliases() {
        let mut tab = SymTab::new();
        let math_src = "def add(a, b):\n    return a + b\n";
        let main_src = "from pkg.math_ops import add as plus\nprint(plus(1, 2))\n";
        tab.mark_local("pkg");
        tab.mark_local("pkg.math_ops");
        tab.add_module("pkg.math_ops", PathBuf::from("pkg/math_ops.py"), math_src, &parse(math_src));
        tab.add_module("__main__", PathBuf::from("main.py"), main_src, &parse(main_src));
        tab.resolve_imports();
        let d = tab.lookup("pkg.math_ops", "add").expect("add defined");
        assert_eq!(d.kind, DefKind::Function);
        assert_eq!(d.line, 1);
        assert_eq!(d.signature.as_deref(), Some("def add(a, b)"));
        assert_eq!(tab.lookup("__main__", "plus").map(|d| d.name.as_str()), Some("add"));
        assert!(tab.check_cycles().is_ok());
        assert!(tab.diagnostics.is_empty());
    }

    #[test]
    fn detects_duplicates_and_cycles() {
        let mut tab = SymTab::new();
        let a_src = "import b\ndef f():\n    return 1\ndef f():\n    return 2\n";
        let b_src = "import a\ndef g():\n    return 1\n";
        tab.mark_local("a");
        tab.mark_local("b");
        tab.add_module("a", PathBuf::from("a.py"), a_src, &parse(a_src));
        tab.add_module("b", PathBuf::from("b.py"), b_src, &parse(b_src));
        tab.resolve_imports();
        assert_eq!(tab.diagnostics.len(), 1);
        assert!(tab.diagnostics[0].contains("duplicate definition of 'f'"));
        assert!(tab.diagnostics[0].contains("line 4"));
        let err = tab.check_cycles().unwrap_err();
        assert!(err.contains("circular local import"), "got: {}", err);
    }
}
