//! Dependency-free `.env` parser.
//!
//! Supports `KEY=VALUE`, an optional `export` prefix, `#` full-line comments and
//! inline comments (whitespace before `#`), single and double quoted values
//! (including multi-line quoted values), and double-quote escapes (`\n`, `\r`,
//! `\t`, `\"`, `\\`, `\$`).
//!
//! Error messages deliberately name the key and line only — never the value.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use crate::errors::EnvSyncError;
use crate::pytext::{py_splitlines, py_strip};

fn assign_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:export\s+)?([A-Za-z_][A-Za-z0-9_.\-]*)\s*=\s*(.*)$").expect("assign regex")
    })
}

/// Match the `KEY=VALUE` assignment prefix of a stripped line.
/// Returns `(key, raw_rest)` where `raw_rest` is the text after the `=`.
pub fn match_assignment(stripped: &str) -> Option<(String, String)> {
    let caps = assign_re().captures(stripped)?;
    let key = caps.get(1)?.as_str().to_string();
    let rest = caps
        .get(2)
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    Some((key, rest))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvEntry {
    pub key: String,
    pub value: String,
    pub line: usize,
    pub quote: Option<char>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedEnv {
    pub entries: Vec<EnvEntry>,
    pub duplicates: Vec<(String, usize, usize)>,
}

impl ParsedEnv {
    /// Unique keys in order of first appearance.
    pub fn keys(&self) -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        let mut set: HashMap<&str, ()> = HashMap::new();
        for entry in &self.entries {
            if set.insert(entry.key.as_str(), ()).is_none() {
                seen.push(entry.key.clone());
            }
        }
        seen
    }

    /// Last definition wins, matching dotenv loaders. First-seen order is kept
    /// (like a Python dict).
    pub fn mapping(&self) -> Vec<(String, EnvEntry)> {
        let mut out: Vec<(String, EnvEntry)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for entry in &self.entries {
            if let Some(&slot) = index.get(&entry.key) {
                out[slot].1 = entry.clone();
            } else {
                index.insert(entry.key.clone(), out.len());
                out.push((entry.key.clone(), entry.clone()));
            }
        }
        out
    }
}

fn decode_double_escapes(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;
    let n = chars.len();
    while i < n {
        let ch = chars[i];
        if ch == '\\' && i + 1 < n {
            let nxt = chars[i + 1];
            match nxt {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '$' => out.push('$'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
            i += 2;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// Byte offset of the closing quote in `text`, or `None`.
fn find_closing_quote(text: &str, quote: char) -> Option<usize> {
    if quote == '\'' {
        return text.find('\'');
    }
    let mut iter = text.char_indices();
    while let Some((idx, ch)) = iter.next() {
        if ch == '\\' {
            iter.next();
            continue;
        }
        if ch == '"' {
            return Some(idx);
        }
    }
    None
}

fn split_inline_comment(text: &str) -> (&str, Option<&str>) {
    for (idx, ch) in text.char_indices() {
        if ch == '#' && idx > 0 {
            let prev = text[..idx].chars().next_back().unwrap_or('\0');
            if crate::pytext::is_py_space(prev) {
                return (&text[..idx], Some(&text[idx + 1..]));
            }
        }
    }
    (text, None)
}

/// Parse an `.env` document into entries. Raises `EnvSyncError` without leaking values.
pub fn parse_env(text: &str) -> Result<ParsedEnv, EnvSyncError> {
    let mut parsed = ParsedEnv::default();
    let mut first_line: HashMap<String, usize> = HashMap::new();
    let mut errors: Vec<String> = Vec::new();
    let lines = py_splitlines(text);
    let mut i = 0usize;
    let n = lines.len();

    let add = |parsed: &mut ParsedEnv, first_line: &mut HashMap<String, usize>, entry: EnvEntry| {
        if let Some(&first) = first_line.get(&entry.key) {
            parsed
                .duplicates
                .push((entry.key.clone(), first, entry.line));
        } else {
            first_line.insert(entry.key.clone(), entry.line);
        }
        parsed.entries.push(entry);
    };

    while i < n {
        let lineno = i + 1;
        let stripped = py_strip(lines[i]);
        i += 1;
        if stripped.is_empty() || stripped.starts_with('#') {
            continue;
        }
        let Some((key, raw_rest)) = match_assignment(stripped) else {
            errors.push(format!("line {lineno}: expected KEY=VALUE"));
            continue;
        };
        let rest = py_strip(&raw_rest);
        let mut comment: Option<String> = None;

        if rest.starts_with('"') || rest.starts_with('\'') {
            let quote = rest.chars().next().unwrap();
            let mut body = rest[quote.len_utf8()..].to_string();
            let mut value: Option<String> = None;
            loop {
                if let Some(closing) = find_closing_quote(&body, quote) {
                    let after = py_strip(&body[closing + quote.len_utf8()..]);
                    let inner = &body[..closing];
                    let decoded = if quote == '"' {
                        decode_double_escapes(inner)
                    } else {
                        inner.to_string()
                    };
                    value = Some(decoded);
                    if !after.is_empty() {
                        if let Some(rest_after) = after.strip_prefix('#') {
                            let trimmed = py_strip(rest_after);
                            if !trimmed.is_empty() {
                                comment = Some(trimmed.to_string());
                            }
                        } else {
                            errors.push(format!(
                                "line {lineno}: unexpected text after the closing quote of {key}"
                            ));
                        }
                    }
                    break;
                }
                if i >= n {
                    errors.push(format!(
                        "line {lineno}: unterminated {quote}-quoted value for {key}"
                    ));
                    break;
                }
                body.push('\n');
                body.push_str(lines[i]);
                i += 1;
            }
            if let Some(value) = value {
                add(
                    &mut parsed,
                    &mut first_line,
                    EnvEntry {
                        key,
                        value,
                        line: lineno,
                        quote: Some(quote),
                        comment,
                    },
                );
            }
        } else {
            let (value_part, comment_part) = split_inline_comment(&raw_rest);
            let value = py_strip(value_part).to_string();
            if let Some(part) = comment_part {
                let trimmed = py_strip(part);
                if !trimmed.is_empty() {
                    comment = Some(trimmed.to_string());
                }
            }
            add(
                &mut parsed,
                &mut first_line,
                EnvEntry {
                    key,
                    value,
                    line: lineno,
                    quote: None,
                    comment,
                },
            );
        }
    }

    if !errors.is_empty() {
        return Err(EnvSyncError::new(errors.join("; ")));
    }
    Ok(parsed)
}
