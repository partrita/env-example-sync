//! The committed example outputs must reproduce byte-for-byte from fresh runs.

mod common;

use common::*;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn test_committed_outputs_match_fresh_runs() {
    let root = repo_root();
    let env_file = "examples/.env.sample";
    let example_file = "examples/.env.example.sample";

    let out = run_cli(&["diff", env_file, example_file, "--fail-on-drift"], &root);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stdout_text(&out),
        fs::read_to_string(root.join("examples/diff.txt")).unwrap()
    );

    let out = run_cli(
        &["diff", env_file, example_file, "--format", "markdown"],
        &root,
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout_text(&out),
        fs::read_to_string(root.join("examples/diff.md")).unwrap()
    );

    let out = run_cli(&["diff", env_file, example_file, "--format", "json"], &root);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout_text(&out),
        fs::read_to_string(root.join("examples/diff.json")).unwrap()
    );

    let out = run_cli(&["sync", env_file, example_file], &root);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout_text(&out),
        fs::read_to_string(root.join("examples/sync_preview.env")).unwrap()
    );
    assert!(stderr_text(&out).contains("dry-run"));

    let out = run_cli(
        &["check-refs", "examples/app.py", "--env", example_file],
        &root,
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stdout_text(&out),
        fs::read_to_string(root.join("examples/check_refs.txt")).unwrap()
    );
}

#[test]
fn test_demo_outputs_never_contain_demo_secrets() {
    let root = repo_root();
    let secrets = [
        "localdevpw",
        "0123456789abcdef",
        "dev-only-smtp-password",
        "sk_test_demo_not_a_real_key",
    ];
    for name in [
        "diff.txt",
        "diff.md",
        "diff.json",
        "sync_preview.env",
        "check_refs.txt",
    ] {
        let text = fs::read_to_string(root.join("examples").join(name)).unwrap();
        for secret in secrets {
            assert!(
                !text.contains(secret),
                "{secret} leaked into examples/{name}"
            );
        }
    }
}

#[test]
fn test_demo_numbers() {
    let root = repo_root();
    let data = env_example_sync::json::parse(
        &fs::read_to_string(root.join("examples/diff.json")).unwrap(),
    )
    .unwrap();
    let counts = data.get("counts").unwrap();
    assert_eq!(
        counts.get("drift").unwrap(),
        &env_example_sync::json::JsonValue::Int(3)
    );
    assert_eq!(
        counts.get("missing_in_example").unwrap(),
        &env_example_sync::json::JsonValue::Int(2)
    );
    assert_eq!(
        counts.get("same_value").unwrap(),
        &env_example_sync::json::JsonValue::Int(1)
    );
    assert_eq!(
        counts.get("duplicate_in_env").unwrap(),
        &env_example_sync::json::JsonValue::Int(1)
    );
    assert_eq!(
        counts.get("extra_in_example").unwrap(),
        &env_example_sync::json::JsonValue::Int(1)
    );
    assert_eq!(
        data.get("drift").unwrap(),
        &env_example_sync::json::JsonValue::Bool(true)
    );
    let refs = fs::read_to_string(root.join("examples/check_refs.txt")).unwrap();
    for key in [
        "MISSING",
        "FEATURE_NEW_UI",
        "AWS_BUCKET",
        "SENTRY_DSN",
        "FASTAPI_WORKERS",
    ] {
        assert!(refs.contains(key), "{key}");
    }
}

#[test]
fn test_demo_sync_preview_fixes_the_expected_keys() {
    let preview = fs::read_to_string(repo_root().join("examples/sync_preview.env")).unwrap();
    assert!(preview.contains("SMTP_PASSWORD=YOUR_SMTP_PASSWORD\n"));
    assert!(preview.contains("STRIPE_API_KEY=YOUR_STRIPE_API_KEY\n"));
    assert!(preview.contains("FEATURE_NEW_UI=true\n"));
    assert!(preview.contains("# Application"));
}

#[test]
fn test_run_demo_script_is_executable_and_deterministic() {
    let root = repo_root();
    let script = root.join("examples/run_demo.sh");
    assert!(script.exists());
    let out = Command::new("bash")
        .arg(&script)
        .current_dir(&root)
        .env("ENV_EXAMPLE_SYNC_BIN", bin())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout_text(&out).contains("examples regenerated"));
}
