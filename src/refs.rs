//! Scan source code for environment-variable references and compare with an env file.
//!
//! Reports key names and source locations only — never env values.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path as FsPath;
use std::sync::OnceLock;

use regex::{Captures, Regex};

use crate::errors::EnvSyncError;
use crate::json::{dump_pretty, JsonValue};
use crate::parser::parse_env;
use crate::pytext::{char_len, join_display, normalise_path, pad_right, path_suffix};
use crate::VERSION;

pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

const SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    ".venv",
    "venv",
    "env",
    "dist",
    "build",
    "__pycache__",
    ".pytest_cache",
    ".ruff_cache",
    ".mypy_cache",
    ".tox",
    ".nox",
    ".eggs",
    ".next",
    ".nuxt",
    "coverage",
    "htmlcov",
    "vendor",
    "target",
];

const SHELL_BUILTINS: &[&str] = &[
    "PATH",
    "HOME",
    "PWD",
    "OLDPWD",
    "USER",
    "LOGNAME",
    "SHELL",
    "IFS",
    "TERM",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TMPDIR",
    "HOSTNAME",
    "UID",
    "EUID",
    "PPID",
    "RANDOM",
    "SECONDS",
    "LINENO",
    "BASH_SOURCE",
    "FUNCNAME",
    "BASH_REMATCH",
    "PS1",
    "PS2",
    "PS3",
    "PS4",
    "EDITOR",
    "VISUAL",
    "PAGER",
    "TZ",
    "OSTYPE",
    "BASH_VERSION",
    "SHLVL",
    "_",
];

fn lang_for(path: &str) -> Option<&'static str> {
    let suffix = path_suffix(path).to_lowercase();
    Some(match suffix.as_str() {
        ".py" | ".pyw" => "py",
        ".js" | ".jsx" | ".mjs" | ".cjs" | ".ts" | ".tsx" | ".vue" | ".svelte" => "js",
        ".go" => "go",
        ".rb" => "rb",
        ".php" => "php",
        ".java" | ".kt" | ".kts" => "jvm",
        ".sh" | ".bash" | ".zsh" => "sh",
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefHit {
    pub key: String,
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefReport {
    pub path: String,
    pub env_file: String,
    pub env_keys: Vec<String>,
    pub files_scanned: usize,
    pub refs_found: usize,
    pub dynamic_refs: usize,
    pub skipped_large: usize,
    pub missing: Vec<String>,
    pub unused: Vec<String>,
    /// Key -> sorted (file, line) locations, in first-seen key order.
    pub references: Vec<(String, Vec<(String, usize)>)>,
}

impl RefReport {
    pub fn passed(&self) -> bool {
        self.missing.is_empty()
    }

    pub fn references_of(&self, key: &str) -> &[(String, usize)] {
        self.references
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_slice())
            .unwrap_or(&[])
    }

    pub fn to_json(&self) -> JsonValue {
        let missing = JsonValue::Array(
            self.missing
                .iter()
                .map(|key| {
                    let references = JsonValue::Array(
                        self.references_of(key)
                            .iter()
                            .map(|(f, line)| {
                                JsonValue::obj(vec![
                                    ("file", JsonValue::str(f)),
                                    ("line", JsonValue::Int(*line as i64)),
                                ])
                            })
                            .collect(),
                    );
                    JsonValue::obj(vec![
                        ("key", JsonValue::str(key)),
                        ("references", references),
                        ("suggestion", JsonValue::str(&format!("{key}=YOUR_{key}"))),
                    ])
                })
                .collect(),
        );
        JsonValue::obj(vec![
            ("tool", JsonValue::str("env-example-sync")),
            ("version", JsonValue::str(VERSION)),
            ("mode", JsonValue::str("check-refs")),
            ("path", JsonValue::str(&self.path)),
            ("env_file", JsonValue::str(&self.env_file)),
            ("env_keys", JsonValue::Int(self.env_keys.len() as i64)),
            ("files_scanned", JsonValue::Int(self.files_scanned as i64)),
            ("refs_found", JsonValue::Int(self.refs_found as i64)),
            ("unique_keys", JsonValue::Int(self.references.len() as i64)),
            ("dynamic_refs", JsonValue::Int(self.dynamic_refs as i64)),
            (
                "skipped_large_files",
                JsonValue::Int(self.skipped_large as i64),
            ),
            ("missing", missing),
            (
                "unused",
                JsonValue::Array(self.unused.iter().map(|k| JsonValue::str(k)).collect()),
            ),
            ("passed", JsonValue::Bool(self.passed())),
        ])
    }
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

fn is_py_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Scan `re` over `text`, rejecting matches whose preceding character fails
/// `accept_prev` — a stand-in for Python's fixed-width look-behind assertions.
fn scan_filtered(
    re: &Regex,
    text: &str,
    accept_prev: impl Fn(Option<char>) -> bool,
    mut on_match: impl FnMut(&Captures<'_>, usize),
) {
    let mut start = 0usize;
    // Allow a match to start at the final char; guard against zero-length matches.
    while start <= text.len() {
        let Some(caps) = re.captures(&text[start..]) else {
            break;
        };
        let m = caps.get(0).expect("group 0");
        let abs_start = start + m.start();
        let abs_end = start + m.end();
        let prev = text[..abs_start].chars().next_back();
        if accept_prev(prev) {
            on_match(&caps, abs_start);
            if abs_end == abs_start {
                match text[abs_end..].chars().next() {
                    Some(ch) => start = abs_end + ch.len_utf8(),
                    None => break,
                }
            } else {
                start = abs_end;
            }
        } else {
            match text[abs_start..].chars().next() {
                Some(ch) => start = abs_start + ch.len_utf8(),
                None => break,
            }
        }
    }
}

fn line_of(text: &str, byte_pos: usize) -> usize {
    text.as_bytes()[..byte_pos]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

/// Blank out matched spans while keeping character offsets (and newlines) intact.
fn blank_spans(text: &str, spans: &[(usize, usize)], out: &mut String) {
    if spans.is_empty() {
        out.push_str(text);
        return;
    }
    let mut cursor = 0usize;
    let mut result = String::with_capacity(text.len());
    for &(s, e) in spans {
        if s > cursor {
            result.push_str(&text[cursor..s]);
        }
        for ch in text[s..e].chars() {
            if ch == '\n' {
                result.push('\n');
            } else {
                result.push(' ');
            }
        }
        cursor = e;
    }
    if cursor < text.len() {
        result.push_str(&text[cursor..]);
    }
    out.clear();
    out.push_str(&result);
}

fn blank_finditer(text: &str, re: &Regex) -> String {
    let spans: Vec<(usize, usize)> = re.find_iter(text).map(|m| (m.start(), m.end())).collect();
    let mut out = String::new();
    blank_spans(text, &spans, &mut out);
    out
}

fn blank_filtered(text: &str, re: &Regex, accept_prev: impl Fn(Option<char>) -> bool) -> String {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    scan_filtered(re, text, accept_prev, |caps, abs_start| {
        let m = caps.get(0).unwrap();
        spans.push((abs_start, abs_start + (m.end() - m.start())));
    });
    let mut out = String::new();
    blank_spans(text, &spans, &mut out);
    out
}

/// Blank out comments while keeping character offsets (and newlines) intact.
pub fn strip_comments(text: &str, lang: &str) -> String {
    static BLOCK: OnceLock<Regex> = OnceLock::new();
    static LINE: OnceLock<Regex> = OnceLock::new();
    static HASH_LINE: OnceLock<Regex> = OnceLock::new();
    static HASH_AFTER_WS: OnceLock<Regex> = OnceLock::new();
    let block = re(&BLOCK, r"(?s)/\*.*?\*/");
    let line = re(&LINE, r"//[^\n]*");
    let hash_line = re(&HASH_LINE, r"(?m)^[ \t]*#[^\n]*");
    let hash_after_ws = re(&HASH_AFTER_WS, r"#[^\n]*");

    let mut text = text.to_string();
    if matches!(lang, "js" | "go" | "jvm" | "php") {
        text = blank_finditer(&text, block);
        text = blank_finditer(&text, line);
    }
    if matches!(lang, "py" | "sh" | "rb" | "php") {
        text = blank_finditer(&text, hash_line);
        text = blank_filtered(&text, hash_after_ws, |prev| {
            prev.map(crate::pytext::is_py_space).unwrap_or(false)
        });
    }
    text
}

fn pattern_re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    re(cell, pattern)
}

fn scan_lang(text: &str, lang: &str) -> (Vec<(String, usize)>, usize) {
    let mut hits: Vec<(String, usize)> = Vec::new();
    let line = |pos: usize| line_of(text, pos);
    let key_of = |caps: &Captures<'_>| {
        caps.name("key")
            .map(|m| m.as_str().to_string())
            .unwrap_or_default()
    };

    let note_lookbehind = |prev: Option<char>| -> bool {
        match prev {
            None => true,
            Some(ch) => !is_py_word(ch) && ch != '.',
        }
    };

    match lang {
        "py" => {
            static P1: OnceLock<Regex> = OnceLock::new();
            static P2: OnceLock<Regex> = OnceLock::new();
            static P3: OnceLock<Regex> = OnceLock::new();
            static P4: OnceLock<Regex> = OnceLock::new();
            static P5: OnceLock<Regex> = OnceLock::new();
            static P6: OnceLock<Regex> = OnceLock::new();
            let kp = r"(?P<key>[A-Za-z_][A-Za-z0-9_.]*)";
            let p1 = pattern_re(&P1, &format!(r#"os\.getenv\(\s*["']{kp}["']"#));
            let p2 = pattern_re(&P2, &format!(r#"getenv\(\s*["']{kp}["']"#));
            let p3 = pattern_re(
                &P3,
                &format!(r#"os\.environ(?:\.get|\.setdefault|\.pop)\(\s*["']{kp}["']"#),
            );
            let p4 = pattern_re(&P4, &format!(r#"os\.environ\[\s*["']{kp}["']\s*\]"#));
            let p5 = pattern_re(
                &P5,
                &format!(r#"environ(?:\.get|\.setdefault|\.pop)\(\s*["']{kp}["']"#),
            );
            let p6 = pattern_re(&P6, &format!(r#"environ\[\s*["']{kp}["']\s*\]"#));
            for caps in p1.captures_iter(text) {
                hits.push((key_of(&caps), line(caps.get(0).unwrap().start())));
            }
            scan_filtered(p2, text, note_lookbehind, |caps, start| {
                hits.push((key_of(caps), line(start)));
            });
            for caps in p3.captures_iter(text) {
                hits.push((key_of(&caps), line(caps.get(0).unwrap().start())));
            }
            for caps in p4.captures_iter(text) {
                hits.push((key_of(&caps), line(caps.get(0).unwrap().start())));
            }
            scan_filtered(p5, text, note_lookbehind, |caps, start| {
                hits.push((key_of(caps), line(start)));
            });
            scan_filtered(p6, text, note_lookbehind, |caps, start| {
                hits.push((key_of(caps), line(start)));
            });
        }
        "js" => {
            static P1: OnceLock<Regex> = OnceLock::new();
            static P2: OnceLock<Regex> = OnceLock::new();
            static P3: OnceLock<Regex> = OnceLock::new();
            static P4: OnceLock<Regex> = OnceLock::new();
            static P5: OnceLock<Regex> = OnceLock::new();
            let kj = r"(?P<key>[A-Za-z_][A-Za-z0-9_]*)";
            let p1 = pattern_re(&P1, &format!(r"\bprocess\.env\.{kj}"));
            let p2 = pattern_re(&P2, &format!(r#"\bprocess\.env\[\s*["']{kj}["']\s*\]"#));
            let p3 = pattern_re(&P3, &format!(r"\bimport\.meta\.env\.{kj}"));
            let p4 = pattern_re(
                &P4,
                &format!(r#"\bimport\.meta\.env\[\s*["']{kj}["']\s*\]"#),
            );
            let p5 = pattern_re(&P5, &format!(r#"\bDeno\.env\.get\(\s*["']{kj}["']"#));
            for p in [p1, p2, p3, p4, p5] {
                for caps in p.captures_iter(text) {
                    hits.push((key_of(&caps), line(caps.get(0).unwrap().start())));
                }
            }
            // Destructured keys: `const { A, B: alias } = process.env`
            static DESTR: OnceLock<Regex> = OnceLock::new();
            static IDENT: OnceLock<Regex> = OnceLock::new();
            let destr = pattern_re(
                &DESTR,
                r"\b(?:const|let|var)\s*\{([^}]*)\}\s*=\s*process\.env\b",
            );
            let ident = pattern_re(&IDENT, r"^[A-Za-z_][A-Za-z0-9_]*$");
            for caps in destr.captures_iter(text) {
                let start = caps.get(0).unwrap().start();
                let ln = line(start);
                let body = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                for raw_item in body.split(',') {
                    let item = crate::pytext::py_strip(raw_item);
                    if item.is_empty() || item.starts_with("...") {
                        continue;
                    }
                    let item = crate::pytext::py_strip(
                        item.split_once('=').map(|(a, _)| a).unwrap_or(item),
                    );
                    let key_part = if let Some((left, _)) = item.split_once(':') {
                        crate::pytext::py_strip(left)
                    } else {
                        crate::pytext::py_strip(item)
                    };
                    if ident.is_match(key_part) {
                        hits.push((key_part.to_string(), ln));
                    }
                }
            }
        }
        "go" => {
            static P: OnceLock<Regex> = OnceLock::new();
            let p = pattern_re(
                &P,
                r#"\bos\.(?:Getenv|LookupEnv)\(\s*"(?P<key>[A-Za-z_][A-Za-z0-9_]*)"#,
            );
            for caps in p.captures_iter(text) {
                hits.push((key_of(&caps), line(caps.get(0).unwrap().start())));
            }
        }
        "rb" => {
            static P1: OnceLock<Regex> = OnceLock::new();
            static P2: OnceLock<Regex> = OnceLock::new();
            let p1 = pattern_re(
                &P1,
                r#"\bENV\[\s*["'](?P<key>[A-Za-z_][A-Za-z0-9_]*)["']\s*\]"#,
            );
            let p2 = pattern_re(
                &P2,
                r#"\bENV\.fetch\(\s*["'](?P<key>[A-Za-z_][A-Za-z0-9_]*)["']"#,
            );
            for caps in p1.captures_iter(text) {
                hits.push((key_of(&caps), line(caps.get(0).unwrap().start())));
            }
            for caps in p2.captures_iter(text) {
                hits.push((key_of(&caps), line(caps.get(0).unwrap().start())));
            }
        }
        "php" => {
            static P1: OnceLock<Regex> = OnceLock::new();
            static P2: OnceLock<Regex> = OnceLock::new();
            let p1 = pattern_re(&P1, r#"getenv\(\s*["'](?P<key>[A-Za-z_][A-Za-z0-9_]*)["']"#);
            let p2 = pattern_re(
                &P2,
                r#"\$_ENV\[\s*["'](?P<key>[A-Za-z_][A-Za-z0-9_]*)["']\s*\]"#,
            );
            scan_filtered(
                p1,
                text,
                |prev| match prev {
                    None => true,
                    Some(ch) => !is_py_word(ch) && ch != '.' && ch != '>',
                },
                |caps, start| {
                    hits.push((key_of(caps), line(start)));
                },
            );
            for caps in p2.captures_iter(text) {
                hits.push((key_of(&caps), line(caps.get(0).unwrap().start())));
            }
        }
        "jvm" => {
            static P: OnceLock<Regex> = OnceLock::new();
            let p = pattern_re(
                &P,
                r#"\bSystem\.getenv\(\s*"(?P<key>[A-Za-z_][A-Za-z0-9_]*)"#,
            );
            for caps in p.captures_iter(text) {
                hits.push((key_of(&caps), line(caps.get(0).unwrap().start())));
            }
        }
        "sh" => {
            static P1: OnceLock<Regex> = OnceLock::new();
            static P2: OnceLock<Regex> = OnceLock::new();
            static ASSIGN: OnceLock<Regex> = OnceLock::new();
            let p1 = pattern_re(&P1, r"\$\{(?P<key>[A-Z_][A-Z0-9_]*)(?:[:?\-+=][^}]*)?\}");
            let p2 = pattern_re(&P2, r"\$(?P<key>[A-Z_][A-Z0-9_]{2,})\b");
            let assign = pattern_re(
                &ASSIGN,
                r"(?:^|[;\s])(?:export\s+|local\s+|readonly\s+|declare(?:\s+-\w+)*\s+)?([A-Z_][A-Z0-9_]*)=",
            );
            let assigned: HashSet<String> = assign
                .captures_iter(text)
                .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
                .collect();
            let keep = |key: String| -> Option<String> {
                if SHELL_BUILTINS.contains(&key.as_str()) || assigned.contains(&key) {
                    None
                } else {
                    Some(key)
                }
            };
            for caps in p1.captures_iter(text) {
                if let Some(key) = keep(key_of(&caps)) {
                    hits.push((key, line(caps.get(0).unwrap().start())));
                }
            }
            for caps in p2.captures_iter(text) {
                if let Some(key) = keep(key_of(&caps)) {
                    hits.push((key, line(caps.get(0).unwrap().start())));
                }
            }
        }
        _ => {}
    }

    let dynamic = match lang {
        "py" => {
            static D1: OnceLock<Regex> = OnceLock::new();
            static D2: OnceLock<Regex> = OnceLock::new();
            let d1 = pattern_re(
                &D1,
                r#"os\.(?:getenv|environ\.get)\(\s*(?:f["']|[A-Za-z_])"#,
            );
            let d2 = pattern_re(&D2, r"os\.environ\[\s*[A-Za-z_]");
            d1.find_iter(text).count() + d2.find_iter(text).count()
        }
        "js" => {
            static D: OnceLock<Regex> = OnceLock::new();
            let d = pattern_re(&D, r"process\.env\[\s*(?:[A-Za-z_$]|`)");
            d.find_iter(text).count()
        }
        _ => 0,
    };
    (hits, dynamic)
}

pub fn scan_text(text: &str, file_label: &str, lang: &str) -> (Vec<RefHit>, usize) {
    let cleaned = strip_comments(text, lang);
    let (raw_hits, dynamic) = scan_lang(&cleaned, lang);
    let hits = raw_hits
        .into_iter()
        .map(|(key, line)| RefHit {
            key,
            file: file_label.to_string(),
            line,
        })
        .collect();
    (hits, dynamic)
}

fn is_dir_following(path: &str) -> bool {
    fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
}

fn walk_collect(dir_display: &str, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir_display) else {
        return;
    };
    let mut dirs: Vec<(String, bool)> = Vec::new();
    let mut file_names: Vec<String> = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path_display = join_display(dir_display, &name);
        let ft = entry.file_type().ok();
        let is_symlink = ft.map(|t| t.is_symlink()).unwrap_or(false);
        let is_dir = if is_symlink {
            is_dir_following(&path_display)
        } else {
            ft.map(|t| t.is_dir()).unwrap_or(false)
        };
        if is_dir {
            dirs.push((name, is_symlink));
        } else {
            file_names.push(name);
        }
    }
    file_names.sort();
    for name in file_names {
        let candidate = join_display(dir_display, &name);
        if lang_for(&candidate).is_some() {
            out.push(candidate);
        }
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, is_symlink) in dirs {
        if is_symlink || SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') {
            continue;
        }
        let child = join_display(dir_display, &name);
        walk_collect(&child, out);
    }
}

/// Collect source files under `root` (already normalised like `str(Path(...))`).
pub fn collect_files(root: &str) -> Vec<String> {
    if fs::metadata(root).map(|m| m.is_file()).unwrap_or(false) {
        return vec![root.to_string()];
    }
    let mut found: Vec<String> = Vec::new();
    if fs::metadata(root).map(|m| m.is_dir()).unwrap_or(false) {
        walk_collect(root, &mut found);
    }
    found
}

fn read_env_text(path: &str) -> Result<String, EnvSyncError> {
    let bytes = fs::read(path).map_err(|e| EnvSyncError::new(crate::cli::os_error_text(&e)))?;
    String::from_utf8(bytes)
        .map(|text| crate::pytext::universal_newlines(&text))
        .map_err(|_| EnvSyncError::new(format!("{path}: not valid UTF-8 text")))
}

/// Check env references under a root path (both given as normalised `str(Path(...))`).
pub fn check_refs(root: &str, env_path: &str) -> Result<RefReport, EnvSyncError> {
    if !FsPath::new(root).exists() {
        return Err(EnvSyncError::new(format!("path not found: {root}")));
    }
    if !fs::metadata(env_path).map(|m| m.is_file()).unwrap_or(false) {
        return Err(EnvSyncError::new(format!("env file not found: {env_path}")));
    }
    let env_text = read_env_text(env_path)?;
    let env_parsed = parse_env(&env_text)?;
    let env_keys = env_parsed.keys();

    let mut report = RefReport {
        path: root.to_string(),
        env_file: env_path.to_string(),
        env_keys: env_keys.clone(),
        ..RefReport::default()
    };
    let files = collect_files(root);
    let mut all_hits: Vec<RefHit> = Vec::new();
    for path in &files {
        let Some(lang) = lang_for(path) else {
            continue;
        };
        let Ok(meta) = fs::metadata(path) else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            report.skipped_large += 1;
            continue;
        }
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let text = crate::pytext::universal_newlines(&String::from_utf8_lossy(&bytes));
        report.files_scanned += 1;
        let (hits, dynamic) = scan_text(&text, path, lang);
        report.refs_found += hits.len();
        report.dynamic_refs += dynamic;
        all_hits.extend(hits);
    }

    let env_set: HashSet<&str> = env_keys.iter().map(|k| k.as_str()).collect();
    let mut ref_index: HashMap<String, usize> = HashMap::new();
    for hit in &all_hits {
        let loc = (hit.file.clone(), hit.line);
        if let Some(&slot) = ref_index.get(&hit.key) {
            if !report.references[slot].1.contains(&loc) {
                report.references[slot].1.push(loc);
            }
        } else {
            ref_index.insert(hit.key.clone(), report.references.len());
            report.references.push((hit.key.clone(), vec![loc]));
        }
    }
    for (_, refs) in report.references.iter_mut() {
        refs.sort();
    }
    let mut missing: Vec<String> = report
        .references
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| !env_set.contains(k.as_str()))
        .collect();
    missing.sort();
    report.missing = missing;
    let ref_keys: HashSet<&str> = report.references.iter().map(|(k, _)| k.as_str()).collect();
    let mut unused: Vec<String> = env_keys
        .iter()
        .filter(|k| !ref_keys.contains(k.as_str()))
        .cloned()
        .collect();
    unused.sort();
    report.unused = unused;
    Ok(report)
}

pub fn render_refs_text(report: &RefReport) -> String {
    let mut lines: Vec<String> = vec![
        format!("env-example-sync check-refs {VERSION}"),
        format!("  path : {}", report.path),
        format!(
            "  env  : {} ({} keys)",
            report.env_file,
            report.env_keys.len()
        ),
        String::new(),
        format!(
            "Scanned {} file(s): {} env reference(s), {} unique key(s), {} dynamic reference(s).",
            report.files_scanned,
            report.refs_found,
            report.references.len(),
            report.dynamic_refs
        ),
    ];
    if !report.missing.is_empty() {
        lines.push(String::new());
        let width = report
            .missing
            .iter()
            .map(|k| char_len(k))
            .max()
            .unwrap_or(0)
            .max(char_len("MISSING"));
        for key in &report.missing {
            let locations = report
                .references_of(key)
                .iter()
                .map(|(f, line)| format!("{f}:{line}"))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!(
                "{}  {}  {}",
                pad_right("MISSING", width),
                pad_right(key, width),
                locations
            ));
        }
    }
    if !report.unused.is_empty() {
        lines.push(String::new());
        lines.push("Unused in code (info): ".to_string() + &report.unused.join(", "));
    }
    lines.push(String::new());
    if !report.missing.is_empty() {
        lines.push(format!(
            "Result: FAIL — {} key(s) referenced in code are missing from {}.",
            report.missing.len(),
            report.env_file
        ));
    } else {
        lines.push(format!(
            "Result: OK — every key referenced in code exists in {}.",
            report.env_file
        ));
    }
    lines.join("\n") + "\n"
}

fn md_cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

pub fn render_refs_markdown(report: &RefReport) -> String {
    let mut lines: Vec<String> = vec![
        "## env-example-sync check-refs".to_string(),
        String::new(),
        format!("- **path**: `{}`", report.path),
        format!(
            "- **env**: `{}` ({} keys)",
            report.env_file,
            report.env_keys.len()
        ),
        format!(
            "- **result**: {} — {} missing, {} reference(s) in {} file(s), {} dynamic",
            if report.missing.is_empty() {
                "OK"
            } else {
                "FAIL"
            },
            report.missing.len(),
            report.refs_found,
            report.files_scanned,
            report.dynamic_refs
        ),
    ];
    if !report.missing.is_empty() {
        lines.push(String::new());
        lines.push("| Key | Where | Suggested placeholder |".to_string());
        lines.push("| --- | --- | --- |".to_string());
        for key in &report.missing {
            let where_text = report
                .references_of(key)
                .iter()
                .map(|(f, line)| format!("`{}:{line}`", md_cell(f)))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!(
                "| `{}` | {} | `{key}=YOUR_{key}` |",
                md_cell(key),
                where_text
            ));
        }
    }
    if !report.unused.is_empty() {
        lines.push(String::new());
        let items: Vec<String> = report.unused.iter().map(|k| format!("`{k}`")).collect();
        lines.push("Unused in code (info): ".to_string() + &items.join(", "));
    }
    lines.join("\n") + "\n"
}

pub fn render_refs(report: &RefReport, fmt: &str) -> String {
    match fmt {
        "json" => dump_pretty(&report.to_json()) + "\n",
        "markdown" => render_refs_markdown(report),
        _ => render_refs_text(report),
    }
}

/// Normalise a user-supplied path the way `str(Path(x))` does.
pub fn normalise_arg(raw: &str) -> String {
    normalise_path(raw)
}
