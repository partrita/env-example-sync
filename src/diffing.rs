//! Compare `.env` with `.env.example`. Findings carry key names and value *types* only.

use std::collections::{HashMap, HashSet};

use crate::infer::{infer_value_type, is_placeholder, looks_secret};
use crate::json::{dump_pretty, JsonValue};
use crate::parser::ParsedEnv;
use crate::pytext::{char_len, pad_right, py_upper};
use crate::VERSION;

pub const TOOL: &str = "env-example-sync";

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "drift" => 0,
        "warn" => 1,
        _ => 2,
    }
}

fn status_help(status: &str) -> (&'static str, &'static str) {
    match status {
        "missing_in_example" => ("drift", "present in .env but absent from .env.example"),
        "same_value" => (
            "drift",
            "example holds the same secret-looking value as .env",
        ),
        "example_looks_like_secret" => ("warn", "example value looks like a real secret"),
        "duplicate_in_env" => ("warn", "defined more than once in .env; last value wins"),
        "duplicate_in_example" => ("warn", "defined more than once in .env.example"),
        _ => ("info", "documented in .env.example but not set in .env"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub key: String,
    pub status: String,
    pub severity: String,
    pub value_type: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffReport {
    pub env_file: String,
    pub example_file: String,
    /// Counts in the v0.1.0 JSON key order.
    pub counts: Vec<(&'static str, i64)>,
    pub findings: Vec<Finding>,
}

impl DiffReport {
    pub fn count(&self, name: &str) -> i64 {
        self.counts
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| *v)
            .unwrap_or(0)
    }

    pub fn drift(&self) -> bool {
        self.count("drift") != 0
    }

    pub fn passed(&self) -> bool {
        !self.drift()
    }

    pub fn to_json(&self) -> JsonValue {
        let counts = JsonValue::Object(
            self.counts
                .iter()
                .map(|(k, v)| ((*k).to_string(), JsonValue::Int(*v)))
                .collect(),
        );
        let findings = JsonValue::Array(
            self.findings
                .iter()
                .map(|f| {
                    JsonValue::obj(vec![
                        ("key", JsonValue::str(&f.key)),
                        ("status", JsonValue::str(&f.status)),
                        ("severity", JsonValue::str(&f.severity)),
                        ("value_type", JsonValue::str(&f.value_type)),
                        ("detail", JsonValue::str(&f.detail)),
                    ])
                })
                .collect(),
        );
        JsonValue::obj(vec![
            ("tool", JsonValue::str(TOOL)),
            ("version", JsonValue::str(VERSION)),
            ("mode", JsonValue::str("diff")),
            ("env_file", JsonValue::str(&self.env_file)),
            ("example_file", JsonValue::str(&self.example_file)),
            ("counts", counts),
            ("drift", JsonValue::Bool(self.drift())),
            ("passed", JsonValue::Bool(self.passed())),
            ("findings", findings),
        ])
    }
}

pub fn diff_env(
    env: &ParsedEnv,
    example: &ParsedEnv,
    env_file: &str,
    example_file: &str,
) -> DiffReport {
    let env_map = env.mapping();
    let ex_map = example.mapping();
    let ex_lookup: HashMap<&str, usize> = ex_map
        .iter()
        .enumerate()
        .map(|(i, (k, _))| (k.as_str(), i))
        .collect();
    let env_lookup: HashMap<&str, usize> = env_map
        .iter()
        .enumerate()
        .map(|(i, (k, _))| (k.as_str(), i))
        .collect();
    let mut findings: Vec<Finding> = Vec::new();
    let mut in_sync: i64 = 0;

    for (key, entry) in &env_map {
        let env_value = &entry.value;
        let Some(&ex_idx) = ex_lookup.get(key.as_str()) else {
            let (severity, detail) = status_help("missing_in_example");
            findings.push(Finding {
                key: key.clone(),
                status: "missing_in_example".to_string(),
                severity: severity.to_string(),
                value_type: infer_value_type(key, env_value).to_string(),
                detail: detail.to_string(),
            });
            continue;
        };
        let example_value = &ex_map[ex_idx].1.value;
        if !env_value.is_empty() && example_value == env_value && looks_secret(key, env_value) {
            let (severity, detail) = status_help("same_value");
            findings.push(Finding {
                key: key.clone(),
                status: "same_value".to_string(),
                severity: severity.to_string(),
                value_type: infer_value_type(key, env_value).to_string(),
                detail: detail.to_string(),
            });
            continue;
        }
        if !example_value.is_empty()
            && looks_secret(key, example_value)
            && !is_placeholder(example_value)
        {
            let (severity, detail) = status_help("example_looks_like_secret");
            findings.push(Finding {
                key: key.clone(),
                status: "example_looks_like_secret".to_string(),
                severity: severity.to_string(),
                value_type: infer_value_type(key, example_value).to_string(),
                detail: detail.to_string(),
            });
            continue;
        }
        in_sync += 1;
    }

    for (key, entry) in &ex_map {
        if !env_lookup.contains_key(key.as_str()) {
            let (severity, detail) = status_help("extra_in_example");
            findings.push(Finding {
                key: key.clone(),
                status: "extra_in_example".to_string(),
                severity: severity.to_string(),
                value_type: infer_value_type(key, &entry.value).to_string(),
                detail: detail.to_string(),
            });
        }
    }

    let mut seen_duplicates: HashSet<&str> = HashSet::new();
    for (key, first, dup) in &env.duplicates {
        if !seen_duplicates.insert(key.as_str()) {
            continue;
        }
        let (severity, _) = status_help("duplicate_in_env");
        let value = &env_map[env_lookup[key.as_str()]].1.value;
        findings.push(Finding {
            key: key.clone(),
            status: "duplicate_in_env".to_string(),
            severity: severity.to_string(),
            value_type: infer_value_type(key, value).to_string(),
            detail: format!(
                "defined more than once in .env (lines {first} and {dup}); last value wins"
            ),
        });
    }
    let mut seen_dup_example: HashSet<&str> = HashSet::new();
    for (key, first, dup) in &example.duplicates {
        if !seen_dup_example.insert(key.as_str()) {
            continue;
        }
        let (severity, _) = status_help("duplicate_in_example");
        let value = &ex_map[ex_lookup[key.as_str()]].1.value;
        findings.push(Finding {
            key: key.clone(),
            status: "duplicate_in_example".to_string(),
            severity: severity.to_string(),
            value_type: infer_value_type(key, value).to_string(),
            detail: format!("defined more than once in .env.example (lines {first} and {dup})"),
        });
    }

    findings.sort_by(|a, b| {
        (
            severity_rank(&a.severity),
            a.status.as_str(),
            a.key.as_str(),
        )
            .cmp(&(
                severity_rank(&b.severity),
                b.status.as_str(),
                b.key.as_str(),
            ))
    });

    let count =
        |status: &str| -> i64 { findings.iter().filter(|f| f.status == status).count() as i64 };
    let missing_in_example = count("missing_in_example");
    let extra_in_example = count("extra_in_example");
    let same_value = count("same_value");
    let example_looks_like_secret = count("example_looks_like_secret");
    let duplicate_in_env = count("duplicate_in_env");
    let duplicate_in_example = count("duplicate_in_example");
    let drift = missing_in_example + same_value;
    let warnings = example_looks_like_secret + duplicate_in_env + duplicate_in_example;
    let info = extra_in_example;
    let counts = vec![
        ("env_keys", env_map.len() as i64),
        ("example_keys", ex_map.len() as i64),
        ("in_sync", in_sync),
        ("missing_in_example", missing_in_example),
        ("extra_in_example", extra_in_example),
        ("same_value", same_value),
        ("example_looks_like_secret", example_looks_like_secret),
        ("duplicate_in_env", duplicate_in_env),
        ("duplicate_in_example", duplicate_in_example),
        ("drift", drift),
        ("warnings", warnings),
        ("info", info),
    ];
    DiffReport {
        env_file: env_file.to_string(),
        example_file: example_file.to_string(),
        counts,
        findings,
    }
}

pub fn render_diff_text(report: &DiffReport) -> String {
    let env_keys = report.count("env_keys");
    let example_keys = report.count("example_keys");
    let in_sync = report.count("in_sync");
    let missing = report.count("missing_in_example");
    let same = report.count("same_value");
    let looks = report.count("example_looks_like_secret");
    let dup_env = report.count("duplicate_in_env");
    let dup_ex = report.count("duplicate_in_example");
    let extra = report.count("extra_in_example");
    let drift = report.count("drift");
    let warnings = report.count("warnings");
    let info = report.count("info");

    let mut lines: Vec<String> = vec![
        format!("env-example-sync diff {VERSION}"),
        format!("  env     : {} ({env_keys} keys)", report.env_file),
        format!("  example : {} ({example_keys} keys)", report.example_file),
        String::new(),
        "Summary".to_string(),
        format!("  in sync                   : {in_sync}"),
        format!("  missing in .env.example   : {missing}  (drift)"),
        format!("  same secret-looking value : {same}  (drift)"),
        format!("  example looks like secret : {looks}  (warn)"),
        format!("  duplicate keys            : {}  (warn)", dup_env + dup_ex),
        format!("  extra in .env.example     : {extra}  (info)"),
    ];
    if !report.findings.is_empty() {
        lines.push(String::new());
        let width_status = report
            .findings
            .iter()
            .map(|f| char_len(&f.status))
            .max()
            .unwrap_or(0)
            .max(char_len("status"));
        let width_key = report
            .findings
            .iter()
            .map(|f| char_len(&f.key))
            .max()
            .unwrap_or(0)
            .max(char_len("key"));
        let width_type = report
            .findings
            .iter()
            .map(|f| char_len(&f.value_type))
            .max()
            .unwrap_or(0)
            .max(char_len("type"));
        lines.push(format!(
            "{}  {}  {}  {}  DETAIL",
            pad_right("SEVERITY", 7),
            pad_right("STATUS", width_status),
            pad_right("KEY", width_key),
            pad_right("TYPE", width_type)
        ));
        for f in &report.findings {
            lines.push(format!(
                "{}  {}  {}  {}  {}",
                pad_right(&py_upper(&f.severity), 7),
                pad_right(&f.status, width_status),
                pad_right(&f.key, width_key),
                pad_right(&f.value_type, width_type),
                f.detail
            ));
        }
    }
    lines.push(String::new());
    if report.drift() {
        lines.push(format!(
            "Result: DRIFT — {drift} drift finding(s), {warnings} warning(s), {info} info. Run `env-example-sync sync` to preview a fix for {}.",
            report.example_file
        ));
    } else {
        lines.push(format!(
            "Result: OK — no drift between {} and {} ({warnings} warning(s), {info} info).",
            report.env_file, report.example_file
        ));
    }
    lines.join("\n") + "\n"
}

fn md_cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

pub fn render_diff_markdown(report: &DiffReport) -> String {
    let env_keys = report.count("env_keys");
    let example_keys = report.count("example_keys");
    let in_sync = report.count("in_sync");
    let missing = report.count("missing_in_example");
    let same = report.count("same_value");
    let looks = report.count("example_looks_like_secret");
    let dup_env = report.count("duplicate_in_env");
    let dup_ex = report.count("duplicate_in_example");
    let extra = report.count("extra_in_example");
    let drift = report.count("drift");
    let warnings = report.count("warnings");
    let info = report.count("info");

    let mut lines: Vec<String> = vec![
        "## env-example-sync diff".to_string(),
        String::new(),
        format!("- **env**: `{}` ({env_keys} keys)", report.env_file),
        format!(
            "- **example**: `{}` ({example_keys} keys)",
            report.example_file
        ),
        format!(
            "- **result**: {} — {drift} drift, {warnings} warning(s), {info} info",
            if report.drift() { "DRIFT" } else { "OK" }
        ),
        String::new(),
        "| Check | Count |".to_string(),
        "| --- | ---: |".to_string(),
        format!("| in sync | {in_sync} |"),
        format!("| missing in .env.example (drift) | {missing} |"),
        format!("| same secret-looking value (drift) | {same} |"),
        format!("| example looks like secret (warn) | {looks} |"),
        format!("| duplicate keys (warn) | {} |", dup_env + dup_ex),
        format!("| extra in .env.example (info) | {extra} |"),
    ];
    if !report.findings.is_empty() {
        lines.push(String::new());
        lines.push("| Severity | Status | Key | Type | Detail |".to_string());
        lines.push("| --- | --- | --- | --- | --- |".to_string());
        for f in &report.findings {
            lines.push(format!(
                "| {} | {} | `{}` | {} | {} |",
                f.severity,
                f.status,
                md_cell(&f.key),
                f.value_type,
                md_cell(&f.detail)
            ));
        }
    }
    lines.join("\n") + "\n"
}

pub fn render_diff(report: &DiffReport, fmt: &str) -> String {
    match fmt {
        "json" => dump_pretty(&report.to_json()) + "\n",
        "markdown" => render_diff_markdown(report),
        _ => render_diff_text(report),
    }
}
