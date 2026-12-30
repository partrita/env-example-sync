//! Command-line interface: `env-example-sync diff|sync|check-refs|version`
//! (argparse-compatible behaviour: same options, help texts, error messages
//! and exit codes as v0.1.0).
//! Deliberate difference: long options must be spelled out in full (argparse's
//! unambiguous-prefix abbreviation is not supported).

use std::fs;
use std::io::Write;
use std::path::Path as FsPath;

use crate::diffing::{diff_env, render_diff};
use crate::errors::EnvSyncError;
use crate::helptext::{
    CHECK_REFS_HELP, CHECK_REFS_USAGE, DIFF_HELP, DIFF_USAGE, SYNC_HELP, SYNC_USAGE, TOP_HELP,
    TOP_USAGE, VERSION_HELP, VERSION_USAGE,
};
use crate::parser::parse_env;
use crate::pytext::{normalise_path, py_repr_str};
use crate::refs::{check_refs, render_refs};
use crate::syncing::{build_synced_example, render_sync_summary};
use crate::{TOOL_NAME, VERSION};

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAIL: i32 = 1;
pub const EXIT_ERROR: i32 = 2;

const FORMAT_CHOICES: &[&str] = &["text", "json", "markdown"];
const PLACEHOLDER_CHOICES: &[&str] = &["auto", "key", "empty", "angle"];
const COMMAND_CHOICES: &[&str] = &["diff", "sync", "check-refs", "version"];

fn strerror_text(errno: i32) -> Option<&'static str> {
    Some(match errno {
        1 => "Operation not permitted",
        2 => "No such file or directory",
        5 => "Input/output error",
        13 => "Permission denied",
        17 => "File exists",
        20 => "Not a directory",
        21 => "Is a directory",
        22 => "Invalid argument",
        28 => "No space left on device",
        30 => "Read-only file system",
        36 => "File name too long",
        40 => "Too many levels of symbolic links",
        _ => return None,
    })
}

/// Python `exc.strerror or exc` for an OSError.
pub fn os_error_text(err: &std::io::Error) -> String {
    match err.raw_os_error() {
        Some(code) => strerror_text(code)
            .map(|s| s.to_string())
            .unwrap_or_else(|| err.to_string()),
        None => err.to_string(),
    }
}

fn write_stdout(text: &str) {
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}

fn write_stderr(text: &str) {
    let mut stderr = std::io::stderr();
    let _ = stderr.write_all(text.as_bytes());
    let _ = stderr.flush();
}

fn top_error(msg: &str) -> i32 {
    write_stderr(&format!("{TOP_USAGE}{TOOL_NAME}: error: {msg}\n"));
    EXIT_ERROR
}

fn sub_error(usage: &str, prog: &str, msg: &str) -> i32 {
    write_stderr(&format!("{usage}{prog}: error: {msg}\n"));
    EXIT_ERROR
}

fn is_negative_number(tok: &str) -> bool {
    let Some(body) = tok.strip_prefix('-') else {
        return false;
    };
    if !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if let Some((int_part, frac)) = body.split_once('.') {
        return int_part.bytes().all(|b| b.is_ascii_digit())
            && !frac.is_empty()
            && frac.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn is_option_like(tok: &str) -> bool {
    tok.starts_with('-') && tok != "-" && !is_negative_number(tok) && !tok.contains(' ')
}

// --------------------------------------------------------------------- options

#[derive(Clone, Copy)]
enum OptKind {
    Flag,
    Value,
    Choice(&'static [&'static str]),
}

struct OptSpec {
    name: &'static str,
    display: &'static str,
    kind: OptKind,
    id: usize,
    group: Option<(&'static str, &'static str)>,
}

const DIFF_OPTS: &[OptSpec] = &[
    OptSpec {
        name: "--format",
        display: "--format",
        kind: OptKind::Choice(FORMAT_CHOICES),
        id: 0,
        group: None,
    },
    OptSpec {
        name: "--fail-on-drift",
        display: "--fail-on-drift",
        kind: OptKind::Flag,
        id: 1,
        group: None,
    },
    OptSpec {
        name: "--output",
        display: "--output",
        kind: OptKind::Value,
        id: 2,
        group: None,
    },
];

const SYNC_OPTS: &[OptSpec] = &[
    OptSpec {
        name: "--write",
        display: "--write",
        kind: OptKind::Flag,
        id: 0,
        group: Some(("write_output", "--write")),
    },
    OptSpec {
        name: "--output",
        display: "--output",
        kind: OptKind::Value,
        id: 1,
        group: Some(("write_output", "--output")),
    },
    OptSpec {
        name: "--keep-comments",
        display: "--keep-comments/--no-keep-comments",
        kind: OptKind::Flag,
        id: 2,
        group: None,
    },
    OptSpec {
        name: "--no-keep-comments",
        display: "--keep-comments/--no-keep-comments",
        kind: OptKind::Flag,
        id: 3,
        group: None,
    },
    OptSpec {
        name: "--placeholder",
        display: "--placeholder",
        kind: OptKind::Choice(PLACEHOLDER_CHOICES),
        id: 4,
        group: None,
    },
    OptSpec {
        name: "--prune",
        display: "--prune",
        kind: OptKind::Flag,
        id: 5,
        group: None,
    },
];

const CHECK_REFS_OPTS: &[OptSpec] = &[
    OptSpec {
        name: "--env",
        display: "--env",
        kind: OptKind::Value,
        id: 0,
        group: None,
    },
    OptSpec {
        name: "--format",
        display: "--format",
        kind: OptKind::Choice(FORMAT_CHOICES),
        id: 1,
        group: None,
    },
    OptSpec {
        name: "--output",
        display: "--output",
        kind: OptKind::Value,
        id: 2,
        group: None,
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum PosMode {
    Many,
    Optional,
    None,
}

struct SubSpec {
    prog: &'static str,
    usage: &'static str,
    help: &'static str,
    opts: &'static [OptSpec],
    pos: PosMode,
}

const DIFF_SPEC: SubSpec = SubSpec {
    prog: "env-example-sync diff",
    usage: DIFF_USAGE,
    help: DIFF_HELP,
    opts: DIFF_OPTS,
    pos: PosMode::Many,
};

const SYNC_SPEC: SubSpec = SubSpec {
    prog: "env-example-sync sync",
    usage: SYNC_USAGE,
    help: SYNC_HELP,
    opts: SYNC_OPTS,
    pos: PosMode::Many,
};

const CHECK_REFS_SPEC: SubSpec = SubSpec {
    prog: "env-example-sync check-refs",
    usage: CHECK_REFS_USAGE,
    help: CHECK_REFS_HELP,
    opts: CHECK_REFS_OPTS,
    pos: PosMode::Optional,
};

const VERSION_SPEC: SubSpec = SubSpec {
    prog: "env-example-sync version",
    usage: VERSION_USAGE,
    help: VERSION_HELP,
    opts: &[],
    pos: PosMode::None,
};

fn find_option<'a>(spec: &'a SubSpec, name: &str) -> Option<&'a OptSpec> {
    spec.opts.iter().find(|o| o.name == name)
}

enum SubOutcome<T> {
    Parsed { state: T, extras: Vec<String> },
    Help(&'static str),
    Error(String),
}

fn parse_sub<T>(
    spec: &SubSpec,
    args: &[String],
    mut state: T,
    mut apply: impl FnMut(&mut T, usize, Option<String>) -> Result<(), String>,
    mut positional: impl FnMut(&mut T, String) -> bool,
) -> SubOutcome<T> {
    let mut extras: Vec<String> = Vec::new();
    let mut seen_groups: Vec<(&'static str, &'static str)> = Vec::new();
    let mut after_dd = false;
    let mut i = 0usize;
    while i < args.len() {
        let tok = args[i].as_str();
        if after_dd {
            if !positional(&mut state, tok.to_string()) {
                extras.push(tok.to_string());
            }
            i += 1;
            continue;
        }
        if tok == "--" {
            if spec.pos == PosMode::None {
                extras.extend(args[i..].iter().cloned());
                break;
            }
            after_dd = true;
            i += 1;
            continue;
        }
        if tok == "-h" || tok == "--help" {
            return SubOutcome::Help(spec.help);
        }
        if let Some(rest) = tok.strip_prefix("--help=") {
            return SubOutcome::Error(format!(
                "argument -h/--help: ignored explicit argument {}",
                py_repr_str(rest)
            ));
        }
        if let Some(rest) = tok.strip_prefix("-h") {
            if !tok.starts_with("--") && !rest.is_empty() {
                // argparse treats `-hX` as the help action and prints help.
                return SubOutcome::Help(spec.help);
            }
        }

        // Split `--opt=value` when the name is a known option.
        let (name, explicit): (&str, Option<String>) = match tok.split_once('=') {
            Some((left, right)) if left.starts_with("--") => (left, Some(right.to_string())),
            _ => (tok, None),
        };
        if let Some(opt) = find_option(spec, name) {
            // Flag options reject an explicit argument.
            if matches!(opt.kind, OptKind::Flag) {
                if let Some(exp) = explicit {
                    return SubOutcome::Error(format!(
                        "argument {}: ignored explicit argument {}",
                        opt.display,
                        py_repr_str(&exp)
                    ));
                }
                let group = opt.group;
                if let Some((group_key, member_display)) = group {
                    if let Some((_, prev)) = seen_groups
                        .iter()
                        .find(|(g, member)| *g == group_key && *member != member_display)
                    {
                        return SubOutcome::Error(format!(
                            "argument {member_display}: not allowed with argument {prev}"
                        ));
                    }
                    seen_groups.push((group_key, member_display));
                }
                if let Err(msg) = apply(&mut state, opt.id, None) {
                    return SubOutcome::Error(msg);
                }
                i += 1;
                continue;
            }
            let (value, next_i) = match explicit {
                Some(v) => (v, i + 1),
                None => match args.get(i + 1) {
                    Some(next) if !is_option_like(next) => (next.clone(), i + 2),
                    _ => {
                        return SubOutcome::Error(format!(
                            "argument {}: expected one argument",
                            opt.display
                        ));
                    }
                },
            };
            if let OptKind::Choice(choices) = opt.kind {
                if !choices.contains(&value.as_str()) {
                    return SubOutcome::Error(format!(
                        "argument {}: invalid choice: {} (choose from {})",
                        opt.display,
                        py_repr_str(&value),
                        choices.join(", ")
                    ));
                }
            }
            let group = opt.group;
            if let Some((group_key, member_display)) = group {
                if let Some((_, prev)) = seen_groups
                    .iter()
                    .find(|(g, member)| *g == group_key && *member != member_display)
                {
                    return SubOutcome::Error(format!(
                        "argument {member_display}: not allowed with argument {prev}"
                    ));
                }
                seen_groups.push((group_key, member_display));
            }
            if let Err(msg) = apply(&mut state, opt.id, Some(value)) {
                return SubOutcome::Error(msg);
            }
            i = next_i;
            continue;
        }
        if is_option_like(tok) {
            extras.push(tok.to_string());
            i += 1;
            continue;
        }
        if !positional(&mut state, tok.to_string()) {
            extras.push(tok.to_string());
        }
        i += 1;
    }
    SubOutcome::Parsed { state, extras }
}

// ---------------------------------------------------------------------- I/O

fn read_text(path_str: &str, label: &str) -> Result<String, EnvSyncError> {
    let path = FsPath::new(path_str);
    if !path.exists() {
        return Err(EnvSyncError::new(format!(
            "{label} file not found: {path_str}"
        )));
    }
    if path.is_dir() {
        return Err(EnvSyncError::new(format!(
            "{label} is a directory, not a file: {path_str}"
        )));
    }
    match fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(|text| crate::pytext::universal_newlines(&text))
            .map_err(|_| EnvSyncError::new(format!("{path_str}: not valid UTF-8 text"))),
        Err(err) => Err(EnvSyncError::new(os_error_text(&err))),
    }
}

fn write_text(path_str: &str, text: &str) -> Result<(), EnvSyncError> {
    let path = FsPath::new(path_str);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(err) = fs::create_dir_all(parent) {
                return Err(EnvSyncError::new(format!(
                    "cannot write {path_str}: {}",
                    os_error_text(&err)
                )));
            }
        }
    }
    fs::write(path, text.as_bytes()).map_err(|err| {
        EnvSyncError::new(format!("cannot write {path_str}: {}", os_error_text(&err)))
    })
}

fn py_realpath(raw: &str) -> String {
    let abs = if raw.starts_with('/') {
        raw.to_string()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => format!("{}/{}", cwd.to_string_lossy(), raw),
            Err(_) => raw.to_string(),
        }
    };
    let mut parts: std::collections::VecDeque<String> = abs
        .split('/')
        .filter(|p| !p.is_empty())
        .map(|p| p.to_string())
        .collect();
    let mut resolved: Vec<String> = Vec::new();
    let mut hops = 0usize;
    while let Some(part) = parts.pop_front() {
        if part == "." {
            continue;
        }
        if part == ".." {
            resolved.pop();
            continue;
        }
        resolved.push(part);
        let candidate = format!("/{}", resolved.join("/"));
        if hops < 40 {
            if let Ok(meta) = fs::symlink_metadata(&candidate) {
                if meta.file_type().is_symlink() {
                    if let Ok(target) = fs::read_link(&candidate) {
                        hops += 1;
                        resolved.pop();
                        let target_str = target.to_string_lossy().into_owned();
                        let target_parts: Vec<String> = target_str
                            .split('/')
                            .filter(|p| !p.is_empty())
                            .map(|p| p.to_string())
                            .collect();
                        if target_str.starts_with('/') {
                            resolved.clear();
                        }
                        for tp in target_parts.into_iter().rev() {
                            parts.push_front(tp);
                        }
                    }
                }
            }
        }
    }
    format!("/{}", resolved.join("/"))
}

fn same_file(a: &str, b: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    if let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b)) {
        return ma.dev() == mb.dev() && ma.ino() == mb.ino();
    }
    py_realpath(a) == py_realpath(b)
}

fn resolve_pair(files: &[String], command: &str) -> Result<(String, String), EnvSyncError> {
    match files.len() {
        0 => Ok((".env".to_string(), ".env.example".to_string())),
        1 => Ok((files[0].clone(), ".env.example".to_string())),
        2 => Ok((files[0].clone(), files[1].clone())),
        _ => Err(EnvSyncError::new(format!(
            "{command} takes at most two files: [.env] [.env.example]"
        ))),
    }
}

// -------------------------------------------------------------------- commands

#[derive(Default)]
struct DiffArgs {
    files: Vec<String>,
    format: String,
    fail_on_drift: bool,
    output: Option<String>,
}

struct SyncArgs {
    files: Vec<String>,
    write: bool,
    output: Option<String>,
    keep_comments: bool,
    placeholder: String,
    prune: bool,
}

impl Default for SyncArgs {
    fn default() -> Self {
        SyncArgs {
            files: Vec::new(),
            write: false,
            output: None,
            keep_comments: true,
            placeholder: "auto".to_string(),
            prune: false,
        }
    }
}

struct CheckRefsArgs {
    path: Option<String>,
    env: String,
    format: String,
    output: Option<String>,
}

impl Default for CheckRefsArgs {
    fn default() -> Self {
        CheckRefsArgs {
            path: None,
            env: ".env.example".to_string(),
            format: "text".to_string(),
            output: None,
        }
    }
}

fn cmd_diff(args: DiffArgs) -> Result<i32, EnvSyncError> {
    let (env_path, ex_path) = resolve_pair(&args.files, "diff")?;
    let env_parsed = parse_env(&read_text(&env_path, "env")?)?;
    let ex_parsed = parse_env(&read_text(&ex_path, "example")?)?;
    let report = diff_env(&env_parsed, &ex_parsed, &env_path, &ex_path);
    let text = render_diff(&report, &args.format);
    if let Some(output) = &args.output {
        write_text(output, &text)?;
        write_stderr(&format!("report written to {output}\n"));
    } else {
        write_stdout(&text);
    }
    if args.fail_on_drift && report.drift() {
        return Ok(EXIT_FAIL);
    }
    Ok(EXIT_OK)
}

fn cmd_sync(args: SyncArgs) -> Result<i32, EnvSyncError> {
    let (env_path, ex_path) = resolve_pair(&args.files, "sync")?;
    if same_file(&env_path, &ex_path) {
        return Err(EnvSyncError::new(
            "refusing to sync: .env and .env.example resolve to the same file",
        ));
    }
    let env_parsed = parse_env(&read_text(&env_path, "env")?)?;
    let example_text = read_text(&ex_path, "example")?;
    let result = build_synced_example(
        &example_text,
        &env_parsed,
        &args.placeholder,
        args.keep_comments,
        args.prune,
    )?;
    if args.write {
        write_text(&ex_path, &result.new_text)?;
        write_stderr(&format!(
            "{}\n",
            render_sync_summary(&result, true, &ex_path)
        ));
    } else if let Some(output) = &args.output {
        if same_file(output, &env_path) {
            return Err(EnvSyncError::new(
                "refusing to write the generated example over the .env file",
            ));
        }
        write_text(output, &result.new_text)?;
        write_stderr(&format!("{}\n", render_sync_summary(&result, true, output)));
    } else {
        write_stdout(&result.new_text);
        write_stderr(&format!(
            "{}\n",
            render_sync_summary(&result, false, &ex_path)
        ));
    }
    Ok(EXIT_OK)
}

fn cmd_check_refs(args: CheckRefsArgs) -> Result<i32, EnvSyncError> {
    let root = normalise_path(args.path.as_deref().unwrap_or("."));
    let env_path = normalise_path(&args.env);
    let report = check_refs(&root, &env_path)?;
    let text = render_refs(&report, &args.format);
    if let Some(output) = &args.output {
        write_text(output, &text)?;
        write_stderr(&format!("report written to {output}\n"));
    } else {
        write_stdout(&text);
    }
    if !report.missing.is_empty() {
        return Ok(EXIT_FAIL);
    }
    Ok(EXIT_OK)
}

// ------------------------------------------------------------------- top level

fn finish<T>(outcome: SubOutcome<T>, spec: &SubSpec, top_extras: Vec<String>) -> Result<T, i32> {
    match outcome {
        SubOutcome::Help(text) => {
            write_stdout(text);
            Err(EXIT_OK)
        }
        SubOutcome::Error(msg) => Err(sub_error(spec.usage, spec.prog, &msg)),
        SubOutcome::Parsed { state, extras } => {
            let mut all_extras = top_extras;
            all_extras.extend(extras);
            if !all_extras.is_empty() {
                return Err(top_error(&format!(
                    "unrecognized arguments: {}",
                    all_extras.join(" ")
                )));
            }
            Ok(state)
        }
    }
}

pub fn run(args: &[String]) -> i32 {
    let mut top_extras: Vec<String> = Vec::new();
    let mut command: Option<String> = None;
    let mut sub_args: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let tok = args[i].as_str();
        if tok == "--" {
            if i + 1 < args.len() {
                command = Some(args[i + 1].clone());
                sub_args = args[i + 2..].to_vec();
            }
            break;
        }
        if tok == "-h" || tok == "--help" {
            write_stdout(TOP_HELP);
            return EXIT_OK;
        }
        if let Some(rest) = tok.strip_prefix("--help=") {
            return top_error(&format!(
                "argument -h/--help: ignored explicit argument {}",
                py_repr_str(rest)
            ));
        }
        if !tok.starts_with("--") && tok.starts_with("-h") && tok.len() > 2 {
            write_stdout(TOP_HELP);
            return EXIT_OK;
        }
        if tok == "--version" {
            write_stdout(&format!("{TOOL_NAME} {VERSION}\n"));
            return EXIT_OK;
        }
        if let Some(rest) = tok.strip_prefix("--version=") {
            return top_error(&format!(
                "argument --version: ignored explicit argument {}",
                py_repr_str(rest)
            ));
        }
        if is_option_like(tok) {
            top_extras.push(tok.to_string());
            i += 1;
            continue;
        }
        command = Some(tok.to_string());
        sub_args = args[i + 1..].to_vec();
        break;
    }

    let Some(command) = command else {
        if !top_extras.is_empty() {
            return top_error(&format!("unrecognized arguments: {}", top_extras.join(" ")));
        }
        write_stderr(TOP_HELP);
        return EXIT_ERROR;
    };
    if !COMMAND_CHOICES.contains(&command.as_str()) {
        return top_error(&format!(
            "argument COMMAND: invalid choice: {} (choose from diff, sync, check-refs, version)",
            py_repr_str(&command)
        ));
    }

    let result: Result<i32, i32> = match command.as_str() {
        "diff" => {
            let outcome = parse_sub::<DiffArgs>(
                &DIFF_SPEC,
                &sub_args,
                DiffArgs::default(),
                |state, id, value| {
                    let value = value.unwrap_or_default();
                    match id {
                        0 => state.format = value,
                        1 => state.fail_on_drift = true,
                        2 => state.output = Some(value),
                        _ => {}
                    }
                    Ok(())
                },
                |state, tok| {
                    state.files.push(tok);
                    true
                },
            );
            match finish(outcome, &DIFF_SPEC, top_extras) {
                Ok(state) => cmd_diff(state).map_err(|e| {
                    write_stderr(&format!("{TOOL_NAME}: error: {e}\n"));
                    EXIT_ERROR
                }),
                Err(code) => Err(code),
            }
        }
        "sync" => {
            let outcome = parse_sub::<SyncArgs>(
                &SYNC_SPEC,
                &sub_args,
                SyncArgs::default(),
                |state, id, value| {
                    let value = value.unwrap_or_default();
                    match id {
                        0 => state.write = true,
                        1 => state.output = Some(value),
                        2 => state.keep_comments = true,
                        3 => state.keep_comments = false,
                        4 => state.placeholder = value,
                        5 => state.prune = true,
                        _ => {}
                    }
                    Ok(())
                },
                |state, tok| {
                    state.files.push(tok);
                    true
                },
            );
            match finish(outcome, &SYNC_SPEC, top_extras) {
                Ok(state) => cmd_sync(state).map_err(|e| {
                    write_stderr(&format!("{TOOL_NAME}: error: {e}\n"));
                    EXIT_ERROR
                }),
                Err(code) => Err(code),
            }
        }
        "check-refs" => {
            let outcome = parse_sub::<CheckRefsArgs>(
                &CHECK_REFS_SPEC,
                &sub_args,
                CheckRefsArgs::default(),
                |state, id, value| {
                    let value = value.unwrap_or_default();
                    match id {
                        0 => state.env = value,
                        1 => state.format = value,
                        2 => state.output = Some(value),
                        _ => {}
                    }
                    Ok(())
                },
                |state, tok| {
                    if state.path.is_none() {
                        state.path = Some(tok);
                        true
                    } else {
                        false
                    }
                },
            );
            match finish(outcome, &CHECK_REFS_SPEC, top_extras) {
                Ok(state) => cmd_check_refs(state).map_err(|e| {
                    write_stderr(&format!("{TOOL_NAME}: error: {e}\n"));
                    EXIT_ERROR
                }),
                Err(code) => Err(code),
            }
        }
        _ => {
            let outcome =
                parse_sub::<()>(&VERSION_SPEC, &sub_args, (), |_, _, _| Ok(()), |_, _| false);
            match finish(outcome, &VERSION_SPEC, top_extras) {
                Ok(()) => {
                    write_stdout(&format!("{TOOL_NAME} {VERSION}\n"));
                    Ok(EXIT_OK)
                }
                Err(code) => Err(code),
            }
        }
    };
    match result {
        Ok(code) | Err(code) => code,
    }
}
