//! Build a safe `.env.example` from `.env` + the existing `.env.example`.

use std::collections::{HashMap, HashSet};

use crate::errors::EnvSyncError;
use crate::infer::{is_placeholder, looks_secret, make_placeholder};
use crate::parser::{match_assignment, parse_env, ParsedEnv};
use crate::pytext::{py_splitlines, py_strip};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncResult {
    pub new_text: String,
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    pub removed: Vec<String>,
    pub kept: usize,
    pub unchanged: bool,
}

pub fn build_synced_example(
    example_text: &str,
    env: &ParsedEnv,
    placeholder: &str,
    keep_comments: bool,
    prune: bool,
) -> Result<SyncResult, EnvSyncError> {
    let example = parse_env(example_text)?;
    let env_map = env.mapping();
    let ex_map = example.mapping();
    let env_lookup: HashMap<&str, &crate::parser::EnvEntry> =
        env_map.iter().map(|(k, e)| (k.as_str(), e)).collect();
    let ex_lookup: HashMap<&str, &str> = ex_map
        .iter()
        .map(|(k, e)| (k.as_str(), e.value.as_str()))
        .collect();
    let mut result = SyncResult::default();

    let lines = py_splitlines(example_text);
    let mut out_lines: Vec<String> = Vec::new();
    let mut present_keys: HashSet<String> = HashSet::new();

    for raw in lines {
        let stripped = py_strip(raw);
        if stripped.is_empty() {
            out_lines.push(raw.to_string());
            continue;
        }
        if stripped.starts_with('#') {
            if keep_comments {
                out_lines.push(raw.to_string());
            }
            continue;
        }
        let Some((key, _)) = match_assignment(stripped) else {
            out_lines.push(raw.to_string());
            continue;
        };
        if present_keys.contains(&key) {
            out_lines.push(raw.to_string());
            continue;
        }
        present_keys.insert(key.clone());

        let Some(env_entry) = env_lookup.get(key.as_str()).copied() else {
            if prune {
                result.removed.push(key);
                continue;
            }
            out_lines.push(raw.to_string());
            result.kept += 1;
            continue;
        };

        let example_value = ex_lookup.get(key.as_str()).copied().unwrap_or("");
        if example_value.is_empty() || is_placeholder(example_value) {
            out_lines.push(raw.to_string());
            result.kept += 1;
            continue;
        }
        if example_value == env_entry.value && looks_secret(&key, &env_entry.value) {
            out_lines.push(format!(
                "{key}={}",
                make_placeholder(&key, &env_entry.value, placeholder).unwrap_or_default()
            ));
            result.replaced.push(key);
            continue;
        }
        if looks_secret(&key, example_value) {
            out_lines.push(format!(
                "{key}={}",
                make_placeholder(&key, &env_entry.value, placeholder).unwrap_or_default()
            ));
            result.replaced.push(key);
            continue;
        }
        out_lines.push(raw.to_string());
        result.kept += 1;
    }

    for (key, entry) in &env_map {
        if present_keys.contains(key) {
            continue;
        }
        out_lines.push(format!(
            "{key}={}",
            make_placeholder(key, &entry.value, placeholder).unwrap_or_default()
        ));
        result.added.push(key.clone());
        present_keys.insert(key.clone());
    }

    let mut text = out_lines.join("\n");
    text = if !py_strip(&text).is_empty() {
        format!("{}\n", text.trim_end_matches('\n'))
    } else {
        String::new()
    };
    result.unchanged = text == example_text;
    result.new_text = text;
    Ok(result)
}

pub fn render_sync_summary(result: &SyncResult, applied: bool, target: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !result.added.is_empty() {
        parts.push(format!(
            "{} key(s) added: {}",
            result.added.len(),
            result.added.join(", ")
        ));
    }
    if !result.replaced.is_empty() {
        parts.push(format!(
            "{} value(s) replaced with placeholders: {}",
            result.replaced.len(),
            result.replaced.join(", ")
        ));
    }
    if !result.removed.is_empty() {
        parts.push(format!(
            "{} key(s) pruned: {}",
            result.removed.len(),
            result.removed.join(", ")
        ));
    }
    if parts.is_empty() {
        parts.push("no changes".to_string());
    }
    let body = parts.join("; ");
    if applied {
        format!("env-example-sync: wrote {target} — {body}")
    } else {
        format!(
            "env-example-sync: dry-run — {body} ({target}). Nothing written; re-run with --write to apply or --output FILE to save the preview."
        )
    }
}
