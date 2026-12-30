//! End-to-end CLI tests ported from the pytest suite (run the release binary).

mod common;

use common::*;
use env_example_sync::json;
use env_example_sync::VERSION;
use std::fs;
use std::path::Path;

const SECRET: &str = "sk_live_ULTRA_SECRET_VALUE_9f8e7d6c5b4a";
const OTHER_SECRET: &str = "postgres://acme:hunter2_super_secret@localhost:5432/acme";

fn make_site(dir: &Path) {
    write_file(
        dir,
        ".env",
        &format!(
            "APP_NAME=acme\nPORT=3000\nJWT_SECRET={SECRET}\nSTRIPE_KEY={SECRET}\nDATABASE_URL={OTHER_SECRET}\nNEW_KEY=https://api.acme.io\n"
        ),
    );
    write_file(dir, ".env.example", "APP_NAME=YOUR_APP_NAME\nPORT=8080\n");
}

#[test]
fn test_version_command() {
    let dir = TempDir::new("version");
    let out = run_cli(&["version"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout_text(&out).trim(),
        format!("env-example-sync {VERSION}")
    );
}

#[test]
fn test_version_flag() {
    let dir = TempDir::new("version_flag");
    let out = run_cli(&["--version"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout_text(&out).contains(&format!("env-example-sync {VERSION}")));
}

#[test]
fn test_help_lists_commands() {
    let dir = TempDir::new("help");
    let out = run_cli(&["--help"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    let text = stdout_text(&out);
    for word in ["diff", "sync", "check-refs", "version"] {
        assert!(text.contains(word), "{word}");
    }
    // subcommand help screens
    for sub in ["diff", "sync", "check-refs", "version"] {
        let out = run_cli(&[sub, "--help"], dir.path());
        assert_eq!(out.status.code(), Some(0), "{sub}");
        assert!(stdout_text(&out).starts_with(&format!("usage: env-example-sync {sub}")));
    }
}

#[test]
fn test_no_command_is_error() {
    let dir = TempDir::new("no_cmd");
    let out = run_cli(&[], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("usage"));
    assert!(stdout_text(&out).is_empty());
}

#[test]
fn test_argparse_errors() {
    let dir = TempDir::new("argparse");
    let cases: &[(&[&str], &str)] = &[
        (&["frob"], "argument COMMAND: invalid choice: 'frob' (choose from diff, sync, check-refs, version)"),
        (&["diff", "--format", "yaml"], "argument --format: invalid choice: 'yaml' (choose from text, json, markdown)"),
        (&["diff", "--bogus"], "unrecognized arguments: --bogus"),
        (&["sync", "--write", "--output", "x"], "argument --output: not allowed with argument --write"),
        (&["sync", "--output", "a", "--write"], "argument --write: not allowed with argument --output"),
        (&["sync", "--keep-comments=1"], "argument --keep-comments/--no-keep-comments: ignored explicit argument '1'"),
        (&["diff", "--format"], "argument --format: expected one argument"),
        (&["diff", "--output"], "argument --output: expected one argument"),
        (&["sync", "--placeholder"], "argument --placeholder: expected one argument"),
        (&["sync", "--placeholder", "weird"], "argument --placeholder: invalid choice: 'weird' (choose from auto, key, empty, angle)"),
        (&["check-refs", "--env"], "argument --env: expected one argument"),
        (&["version", "x"], "unrecognized arguments: x"),
        (&["diff", "-x"], "unrecognized arguments: -x"),
        (&["--help=1"], "argument -h/--help: ignored explicit argument '1'"),
        (&["--version=x"], "argument --version: ignored explicit argument 'x'"),
    ];
    for (args, fragment) in cases {
        let out = run_cli(args, dir.path());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            stderr_text(&out).contains(fragment),
            "{args:?} -> {}",
            stderr_text(&out)
        );
    }
}

#[test]
fn test_diff_default_files_and_exit_codes() {
    let dir = TempDir::new("diff_site");
    make_site(dir.path());
    let out = run_cli(&["diff"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    let text = stdout_text(&out);
    assert!(text.contains("JWT_SECRET"));
    assert!(text.contains("NEW_KEY"));
    assert!(text.contains("Result: DRIFT"));
    assert!(!text.contains(SECRET));
    assert!(!text.contains(OTHER_SECRET));

    let out = run_cli(&["diff", "--fail-on-drift"], dir.path());
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout_text(&out).contains("Result: DRIFT"));
}

#[test]
fn test_diff_clean_pair_exits_zero_with_fail_on_drift() {
    let dir = TempDir::new("diff_clean");
    write_file(
        dir.path(),
        ".env",
        "APP_NAME=acme\nJWT_SECRET=dev-only-jwt-0123456789abcdef\n",
    );
    write_file(
        dir.path(),
        ".env.example",
        "APP_NAME=YOUR_APP_NAME\nJWT_SECRET=YOUR_JWT_SECRET\n",
    );
    let out = run_cli(
        &["diff", ".env", ".env.example", "--fail-on-drift"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
    let text = stdout_text(&out);
    assert!(text.contains("Result: OK"));
    assert!(!text.contains("dev-only-jwt"));
}

#[test]
fn test_diff_formats_and_output_file() {
    let dir = TempDir::new("diff_formats");
    make_site(dir.path());
    let out = run_cli(
        &["diff", "--format", "json", "--output", "report.json"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout_text(&out).is_empty());
    assert!(stderr_text(&out).contains("report written to report.json"));
    let raw = fs::read_to_string(dir.path().join("report.json")).unwrap();
    let data = json::parse(&raw).unwrap();
    assert_eq!(data.get("drift").unwrap(), &json::JsonValue::Bool(true));
    assert!(!raw.contains(SECRET));

    let out = run_cli(&["diff", "--format", "markdown"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    let md = stdout_text(&out);
    assert!(md.starts_with("## env-example-sync diff"));
    assert!(!md.contains(SECRET));
}

#[test]
fn test_diff_missing_file_exit_two() {
    let dir = TempDir::new("diff_missing");
    let out = run_cli(&["diff"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("not found"));
    let out = run_cli(&["diff", ".", ".env.example"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("is a directory, not a file"));
}

#[test]
fn test_diff_parse_error_exit_two_without_leaking_value() {
    let dir = TempDir::new("diff_parse");
    make_site(dir.path());
    write_file(
        dir.path(),
        ".env",
        &format!("GOOD=1\nbroken line with {SECRET}\n"),
    );
    let out = run_cli(&["diff"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    let err = stderr_text(&out);
    assert!(err.contains("line 2"));
    assert!(!err.contains(SECRET));
    assert!(!stdout_text(&out).contains(SECRET));
}

#[test]
fn test_diff_too_many_files() {
    let dir = TempDir::new("diff_many");
    let out = run_cli(&["diff", "a", "b", "c"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("at most two files"));
}

#[test]
fn test_sync_default_is_dry_run_and_does_not_touch_files() {
    let dir = TempDir::new("sync_dry");
    make_site(dir.path());
    let before = fs::read_to_string(dir.path().join(".env.example")).unwrap();
    let out = run_cli(&["sync"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        fs::read_to_string(dir.path().join(".env.example")).unwrap(),
        before
    );
    let preview = stdout_text(&out);
    assert!(preview.contains("JWT_SECRET=YOUR_JWT_SECRET\n"));
    assert!(preview.contains("STRIPE_KEY=YOUR_STRIPE_KEY\n"));
    assert!(preview.contains("NEW_KEY=https://example.com\n"));
    assert!(preview.contains("DATABASE_URL=postgres://example.com\n"));
    assert!(preview.contains("APP_NAME=YOUR_APP_NAME\n"));
    assert!(!preview.contains(SECRET));
    assert!(!preview.contains("hunter2_super_secret"));
    let err = stderr_text(&out);
    assert!(err.contains("dry-run"));
    assert!(err.contains("JWT_SECRET"));
    assert!(!err.contains(SECRET));
}

#[test]
fn test_sync_write_updates_example_in_place() {
    let dir = TempDir::new("sync_write");
    make_site(dir.path());
    let before_env = fs::read_to_string(dir.path().join(".env")).unwrap();
    let out = run_cli(&["sync", "--write"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout_text(&out).is_empty());
    assert!(stderr_text(&out).contains("wrote .env.example"));
    let after = fs::read_to_string(dir.path().join(".env.example")).unwrap();
    assert!(after.contains("JWT_SECRET=YOUR_JWT_SECRET\n"));
    assert!(after.contains("NEW_KEY=https://example.com\n"));
    assert!(!after.contains(SECRET));
    assert!(!after.contains("hunter2_super_secret"));
    assert_eq!(
        fs::read_to_string(dir.path().join(".env")).unwrap(),
        before_env
    );
    // running sync again is a no-op
    let out = run_cli(&["sync", "--write"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(stderr_text(&out).contains("no changes"));
}

#[test]
fn test_sync_output_file_and_guard_against_overwriting_env() {
    let dir = TempDir::new("sync_output");
    make_site(dir.path());
    let out = run_cli(&["sync", "--output", "preview.env"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    let preview = fs::read_to_string(dir.path().join("preview.env")).unwrap();
    assert!(preview.contains("JWT_SECRET=YOUR_JWT_SECRET\n"));
    let example = fs::read_to_string(dir.path().join(".env.example")).unwrap();
    assert!(!example.contains("JWT_SECRET"));

    let env_before = fs::read_to_string(dir.path().join(".env")).unwrap();
    let out = run_cli(&["sync", "--output", ".env"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("refusing to write"));
    assert_eq!(
        fs::read_to_string(dir.path().join(".env")).unwrap(),
        env_before
    );
}

#[test]
fn test_sync_refuses_same_file_for_env_and_example() {
    let dir = TempDir::new("sync_same");
    write_file(dir.path(), ".env", "A=1\n");
    let out = run_cli(&["sync", ".env", ".env"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("same file"));
    let out = run_cli(&["sync", "--output", "x.env", ".env", ".env"], dir.path());
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn test_sync_write_and_output_are_mutually_exclusive() {
    let dir = TempDir::new("sync_mutex");
    make_site(dir.path());
    let out = run_cli(&["sync", "--write", "--output", "x.env"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("not allowed with argument"));
}

#[test]
fn test_sync_placeholder_mode_via_cli() {
    let dir = TempDir::new("sync_placeholder");
    make_site(dir.path());
    let out = run_cli(&["sync", "--placeholder", "angle"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    let preview = stdout_text(&out);
    assert!(preview.contains("JWT_SECRET=<required>\n"));
    assert!(preview.contains("NEW_KEY=<required>\n"));
}

#[test]
fn test_sync_no_keep_comments() {
    let dir = TempDir::new("sync_nokeep");
    make_site(dir.path());
    write_file(
        dir.path(),
        ".env.example",
        "# comment\nAPP_NAME=YOUR_APP_NAME\n",
    );
    let out = run_cli(
        &["sync", "--no-keep-comments", "--output", "out.env"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
    let text = fs::read_to_string(dir.path().join("out.env")).unwrap();
    assert!(!text.contains("# comment"));
    assert!(text.contains("APP_NAME=YOUR_APP_NAME"));
}

#[test]
fn test_check_refs_exit_one_and_formats() {
    let dir = TempDir::new("refs_cli");
    make_site(dir.path());
    write_file(
        dir.path(),
        "app.py",
        "import os\nos.getenv(\"APP_NAME\")\nos.getenv(\"NOT_DOCUMENTED\")\n",
    );
    let out = run_cli(&["check-refs", ".", "--env", ".env.example"], dir.path());
    assert_eq!(out.status.code(), Some(1));
    let text = stdout_text(&out);
    assert!(text.contains("NOT_DOCUMENTED"));
    assert!(text.contains("Result: FAIL"));
    assert!(!text.contains(SECRET));
    assert!(!text.contains(OTHER_SECRET));

    let out = run_cli(
        &[
            "check-refs",
            ".",
            "--env",
            ".env.example",
            "--format",
            "json",
        ],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(1));
    let data = json::parse(&stdout_text(&out)).unwrap();
    let missing = data.get("missing").unwrap().as_array().unwrap();
    assert_eq!(
        missing[0].get("key").unwrap().as_str(),
        Some("NOT_DOCUMENTED")
    );

    let out = run_cli(
        &[
            "check-refs",
            ".",
            "--env",
            ".env.example",
            "--format",
            "markdown",
            "--output",
            "refs.md",
        ],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(1));
    let report = fs::read_to_string(dir.path().join("refs.md")).unwrap();
    assert!(report.contains("NOT_DOCUMENTED"));
    assert!(!report.contains(SECRET));
}

#[test]
fn test_check_refs_exit_zero_when_all_keys_documented() {
    let dir = TempDir::new("refs_ok");
    make_site(dir.path());
    write_file(dir.path(), "app.py", "import os\nos.getenv(\"APP_NAME\")\n");
    let out = run_cli(&["check-refs", ".", "--env", ".env.example"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout_text(&out).contains("Result: OK"));
}

#[test]
fn test_check_refs_missing_path_or_env_exit_two() {
    let dir = TempDir::new("refs_err");
    write_file(dir.path(), ".env.example", "A=1\n");
    let out = run_cli(&["check-refs", "nope"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("path not found"));
    let out = run_cli(&["check-refs", ".", "--env", "missing.env"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("env file not found"));
}

#[test]
fn test_secret_never_leaks_through_any_command() {
    let dir = TempDir::new("leak_sweep");
    make_site(dir.path());
    write_file(dir.path(), "app.py", "import os\nos.getenv(\"APP_NAME\")\n");
    let commands: &[&[&str]] = &[
        &["diff"],
        &["diff", "--format", "json"],
        &["diff", "--format", "markdown"],
        &["diff", "--fail-on-drift"],
        &["sync"],
        &["sync", "--placeholder", "key"],
        &["check-refs", ".", "--env", ".env.example"],
        &[
            "check-refs",
            ".",
            "--env",
            ".env.example",
            "--format",
            "json",
        ],
        &[
            "check-refs",
            ".",
            "--env",
            ".env.example",
            "--format",
            "markdown",
        ],
    ];
    for argv in commands {
        let out = run_cli(argv, dir.path());
        let all = stdout_text(&out) + &stderr_text(&out);
        assert!(!all.contains(SECRET), "{argv:?}");
        assert!(!all.contains("hunter2_super_secret"), "{argv:?}");
    }
}

#[test]
fn test_output_to_unwritable_path_creates_parents() {
    let dir = TempDir::new("out_parents");
    make_site(dir.path());
    let out = run_cli(
        &["diff", "--output", "missing_dir/nested/report.txt"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(dir.path().join("missing_dir/nested/report.txt").exists());
}

#[test]
fn test_invalid_utf8_input_is_error() {
    let dir = TempDir::new("bad_utf8");
    write_bytes(dir.path(), ".env", b"GOOD=1\nBAD=\xff\xfe\n");
    write_file(dir.path(), ".env.example", "GOOD=1\n");
    let out = run_cli(&["diff"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("not valid UTF-8 text"));
}
