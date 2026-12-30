//! Value-shape inference, placeholder detection and placeholder generation.
//!
//! Nothing in this module ever emits or logs a raw value: callers only get type
//! names (`url`, `port`, `bool`, `token`, ...) and generated placeholders.

use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;

use crate::pytext::{char_len, py_lower, py_strip, py_upper};

pub const PLACEHOLDER_MODES: [&str; 4] = ["auto", "key", "empty", "angle"];

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

fn url_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^[A-Za-z][A-Za-z0-9+.\-]*://\S+$")
}
fn email_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^[^@\s]+@[^@\s]+\.[A-Za-z]{2,}$")
}
fn host_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"(?i)^(?:localhost|[a-z0-9\-]+(?:\.[a-z0-9\-]+)+|(?:\d{1,3}\.){3}\d{1,3})(?::\d{1,5})?$",
    )
}
fn int_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^[+-]?\d+$")
}
fn float_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^[+-]?(?:\d+\.\d*|\.\d+)$")
}
fn windows_path_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^[A-Za-z]:[\\/]")
}
fn token_prefix_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"^(?:sk[-_]|pk_(?:live|test)_|rk_(?:live|test)_|gh[pousr]_|github_pat_|glpat-|xox[abprs]-|xapp-|AKIA|ASIA|AIza|ya29\.|npm_|shpat_|sq0[a-z]_|SG\.|hf_|re_|dop_v1_|Bearer\s)",
    )
}
fn jwt_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$")
}
fn token_chars_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^[A-Za-z0-9+/=_\-\.]+$")
}
fn hex_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^[0-9a-fA-F]{32,}$")
}
fn mask_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^[*xX.\-_]{3,}$")
}

const SECRET_PARTS: &[&str] = &[
    "SECRET",
    "SECRETS",
    "TOKEN",
    "TOKENS",
    "PASSWORD",
    "PASSWD",
    "PASS",
    "PWD",
    "PASSCODE",
    "CREDENTIAL",
    "CREDENTIALS",
    "AUTH",
    "AUTHORIZATION",
    "APIKEY",
    "SIGNATURE",
    "SIGNING",
    "PRIVATEKEY",
    "CERT",
    "COOKIE",
    "SESSION",
    "PIN",
];

const KEY_SUFFIX_PREFIXES: &[&str] = &[
    "API",
    "ACCESS",
    "SECRET",
    "PRIVATE",
    "SIGNING",
    "ENCRYPTION",
    "MASTER",
    "LICENSE",
    "CLIENT",
    "WEBHOOK",
    "SERVICE",
    "ADMIN",
    "APP",
    "OPENAI",
    "STRIPE",
    "AWS",
    "GITHUB",
    "SMTP",
    "JWT",
    "DATABASE",
    "DB",
    "REDIS",
    "SENTRY",
    "ANALYTICS",
    "ENCRYPT",
    "HMAC",
];

const PLACEHOLDER_WORDS: &[&str] = &[
    "changeme",
    "change_me",
    "change-me",
    "placeholder",
    "todo",
    "none",
    "null",
    "example",
    "dummy",
    "sample",
    "test",
    "password",
    "secret",
    "token",
    "xxx",
    "xxxx",
    "replace_me",
    "replace-me",
    "fill_me",
    "required",
];

const PLACEHOLDER_PREFIXES: &[&str] = &[
    "your_", "your-", "your ", "example", "replace", "dummy", "sample", "changeme", "todo",
];

const SAFE_HOST_FRAGMENTS: &[&str] = &[
    "example.com",
    "example.org",
    "localhost",
    "127.0.0.1",
    "0.0.0.0",
];

const BOOL_WORDS: &[&str] = &["true", "false", "yes", "no", "on", "off"];

pub fn key_parts(key: &str) -> Vec<String> {
    py_upper(key)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| part.to_string())
        .collect()
}

pub fn is_secret_key(key: &str) -> bool {
    let parts = key_parts(key);
    if parts
        .iter()
        .any(|part| SECRET_PARTS.contains(&part.as_str()))
    {
        return true;
    }
    parts.len() >= 2
        && parts[parts.len() - 1] == "KEY"
        && parts[..parts.len() - 1]
            .iter()
            .any(|p| KEY_SUFFIX_PREFIXES.contains(&p.as_str()))
}

pub fn looks_like_token_value(value: &str) -> bool {
    let v = py_strip(value);
    let length = char_len(v);
    if v.is_empty() || length < 8 {
        return false;
    }
    if token_prefix_re().is_match(v) || jwt_re().is_match(v) {
        return true;
    }
    if hex_re().is_match(v) {
        return true;
    }
    if length >= 24 && token_chars_re().is_match(v) {
        let digits = v.chars().filter(|c| c.is_ascii_digit()).count();
        let letters = v.chars().filter(|c| c.is_alphabetic()).count();
        if digits > 0 && letters > 0 {
            return true;
        }
        let distinct: HashSet<char> = v.chars().collect();
        if distinct.len() >= 12 && length >= 32 {
            return true;
        }
    }
    false
}

/// True when a value reads as a placeholder / safe example rather than a secret.
pub fn is_placeholder(value: &str) -> bool {
    let v = py_strip(value);
    if v.is_empty() {
        return true;
    }
    let low = py_lower(v);
    if PLACEHOLDER_WORDS.contains(&low.as_str()) {
        return true;
    }
    if v.starts_with('<') && v.ends_with('>') {
        return true;
    }
    if v.starts_with("${") && v.ends_with('}') {
        return true;
    }
    if v.contains("{{") && v.contains("}}") {
        return true;
    }
    if PLACEHOLDER_PREFIXES
        .iter()
        .any(|prefix| low.starts_with(prefix))
    {
        return true;
    }
    if mask_re().is_match(v) {
        return true;
    }
    if SAFE_HOST_FRAGMENTS
        .iter()
        .any(|fragment| low.contains(fragment))
    {
        return true;
    }
    false
}

/// Heuristic: does this value look like a real credential that must never sit in `.env.example`?
pub fn looks_secret(key: &str, value: &str) -> bool {
    let v = py_strip(value);
    if v.is_empty() {
        return false;
    }
    if url_re().is_match(v) && v.contains("://") {
        let after = v.split_once("://").map(|(_, rest)| rest).unwrap_or("");
        let authority = after.split_once('/').map(|(a, _)| a).unwrap_or(after);
        if authority.contains('@') {
            let userinfo = authority.rsplit_once('@').map(|(u, _)| u).unwrap_or("");
            if userinfo.contains(':') {
                let password = userinfo.rsplit_once(':').map(|(_, p)| p).unwrap_or("");
                if !password.is_empty()
                    && !is_placeholder(password)
                    && !["pass", "password", "secret", "pwd"].contains(&py_lower(password).as_str())
                {
                    return true;
                }
            }
        }
    }
    if is_placeholder(v) {
        return false;
    }
    if looks_like_token_value(v) {
        return true;
    }
    if is_secret_key(key) && char_len(v) >= 8 {
        return true;
    }
    false
}

pub fn infer_value_type(key: &str, value: &str) -> &'static str {
    let v = py_strip(value);
    if v.is_empty() {
        return "empty";
    }
    if BOOL_WORDS.contains(&py_lower(v).as_str()) {
        return "bool";
    }
    if url_re().is_match(v) {
        return "url";
    }
    if email_re().is_match(v) {
        return "email";
    }
    if (v.starts_with('{') && v.ends_with('}')) || (v.starts_with('[') && v.ends_with(']')) {
        return "json";
    }
    if v.starts_with('/')
        || v.starts_with("./")
        || v.starts_with("../")
        || v.starts_with("~/")
        || windows_path_re().is_match(v)
    {
        return "path";
    }
    if int_re().is_match(v) {
        if py_upper(key).contains("PORT") {
            if let Ok(number) = parse_py_int(v) {
                if (0..=65535).contains(&number) {
                    return "port";
                }
            }
        }
        return "int";
    }
    if float_re().is_match(v) {
        return "float";
    }
    if looks_like_token_value(v) || is_secret_key(key) {
        return "token";
    }
    if host_re().is_match(v) {
        return "host";
    }
    "string"
}

/// Parse an integer string like Python `int(v)` for the ASCII range int_re accepts.
fn parse_py_int(v: &str) -> Result<i128, ()> {
    let text: String = v
        .chars()
        .map(|c| {
            c.to_digit(10)
                .map(|d| char::from_digit(d, 10).unwrap())
                .unwrap_or(c)
        })
        .collect();
    text.parse::<i128>().map_err(|_| ())
}

/// Return the literal text to place after `KEY=` in `.env.example`.
pub fn make_placeholder(key: &str, value: &str, mode: &str) -> Result<String, String> {
    match mode {
        "key" => return Ok(format!("YOUR_{key}")),
        "empty" => return Ok("\"\"".to_string()),
        "angle" => return Ok("<required>".to_string()),
        "auto" => {}
        other => {
            return Err(format!(
                "unknown placeholder mode: {}",
                crate::pytext::py_repr_str(other)
            ))
        }
    }
    let vtype = infer_value_type(key, value);
    Ok(match vtype {
        "url" => {
            let trimmed = py_strip(value);
            let scheme = py_lower(trimmed.split_once("://").map(|(s, _)| s).unwrap_or(""));
            if scheme == "http" || scheme == "https" {
                "https://example.com".to_string()
            } else {
                format!("{scheme}://example.com")
            }
        }
        "port" => "8080".to_string(),
        "int" => "0".to_string(),
        "float" => "0.0".to_string(),
        "bool" => "true".to_string(),
        "email" => "you@example.com".to_string(),
        "json" => "{}".to_string(),
        "path" => {
            let lower = py_lower(key);
            let mut slug = String::new();
            let mut pending_dash = false;
            for ch in lower.chars() {
                if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
                    if pending_dash && !slug.is_empty() {
                        slug.push('-');
                    }
                    pending_dash = false;
                    slug.push(ch);
                } else {
                    pending_dash = true;
                }
            }
            let slug = slug.trim_matches('-');
            format!("/path/to/{slug}")
        }
        "host" => "localhost".to_string(),
        _ => format!("YOUR_{key}"),
    })
}
