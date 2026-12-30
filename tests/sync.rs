//! Sync (generate .env.example) tests ported from the pytest suite.

use env_example_sync::parser::parse_env;
use env_example_sync::syncing::{build_synced_example, render_sync_summary};

const ENV: &str = "\
APP_NAME=acme-docs
PORT=3000
DEBUG=true
LOG_LEVEL=info
DATABASE_URL=postgres://acme:localdevpw@localhost:5432/acme
JWT_SECRET=dev-only-jwt-secret-do-not-use-0123456789abcdef
STRIPE_API_KEY=sk_test_demo_not_a_real_key_000000000000
SMTP_PASSWORD=dev-only-smtp-password
FEATURE_NEW_UI=true
";

const EXAMPLE: &str = "\
# Copy me to .env

# Application
APP_NAME=YOUR_APP_NAME
PORT=8080
DEBUG=false
LOG_LEVEL=info

# Secrets
JWT_SECRET=YOUR_JWT_SECRET
SMTP_PASSWORD=dev-only-smtp-password

# Optional
OPTIONAL_ANALYTICS_KEY=YOUR_OPTIONAL_ANALYTICS_KEY
";

const SECRETS: [&str; 4] = [
    "localdevpw",
    "dev-only-jwt-secret-do-not-use-0123456789abcdef",
    "sk_test_demo_not_a_real_key_000000000000",
    "dev-only-smtp-password",
];

fn build(
    example: &str,
    env: &str,
    placeholder: &str,
    keep_comments: bool,
    prune: bool,
) -> env_example_sync::syncing::SyncResult {
    build_synced_example(
        example,
        &parse_env(env).unwrap(),
        placeholder,
        keep_comments,
        prune,
    )
    .unwrap()
}

#[test]
fn test_appends_missing_keys_and_replaces_leaked_value() {
    let result = build(EXAMPLE, ENV, "auto", true, false);
    assert_eq!(
        result.added,
        vec!["DATABASE_URL", "STRIPE_API_KEY", "FEATURE_NEW_UI"]
    );
    assert_eq!(result.replaced, vec!["SMTP_PASSWORD"]);
    assert!(result.removed.is_empty());
    let text = result.new_text.clone();
    assert!(text.ends_with(
        "OPTIONAL_ANALYTICS_KEY=YOUR_OPTIONAL_ANALYTICS_KEY\n\
         DATABASE_URL=postgres://example.com\n\
         STRIPE_API_KEY=YOUR_STRIPE_API_KEY\n\
         FEATURE_NEW_UI=true\n"
    ));
    assert!(text.contains("SMTP_PASSWORD=YOUR_SMTP_PASSWORD\n"));
    assert!(text.contains("# Copy me to .env"));
    assert!(text.contains("# Secrets"));
    assert!(text.contains("APP_NAME=YOUR_APP_NAME\n"));
    assert!(text.contains("PORT=8080\n"));
    assert!(text.contains("DEBUG=false\n"));
    for secret in SECRETS {
        assert!(!text.contains(secret), "{secret}");
    }
}

#[test]
fn test_curated_non_secret_example_values_are_kept() {
    let result = build(
        "LOG_LEVEL=info\nENV=development\n",
        "LOG_LEVEL=debug\nENV=production\n",
        "auto",
        true,
        false,
    );
    assert!(result.added.is_empty());
    assert!(result.replaced.is_empty());
    assert_eq!(result.new_text, "LOG_LEVEL=info\nENV=development\n");
    assert!(result.unchanged);
    let parsed = parse_env(&result.new_text).unwrap();
    let values: Vec<&str> = parsed.entries.iter().map(|e| e.value.as_str()).collect();
    assert_eq!(values, vec!["info", "development"]);
}

#[test]
fn test_placeholder_like_values_are_kept_even_if_they_match() {
    let content = "APP_NAME=YOUR_APP_NAME\nSMTP_HOST=smtp.example.com\nEMPTY=\n";
    let result = build(content, content, "auto", true, false);
    assert!(result.added.is_empty());
    assert!(result.replaced.is_empty());
    assert_eq!(result.kept, 3);
    assert_eq!(result.new_text, content);
}

#[test]
fn test_secret_looking_example_value_is_replaced_even_when_different_from_env() {
    let result = build(
        "GITHUB_TOKEN=ghp_old_leaked_token_1234567890\n",
        "GITHUB_TOKEN=ghp_current_real_token_1234567890\n",
        "auto",
        true,
        false,
    );
    assert_eq!(result.replaced, vec!["GITHUB_TOKEN"]);
    assert_eq!(result.new_text, "GITHUB_TOKEN=YOUR_GITHUB_TOKEN\n");
    assert!(!result.new_text.contains("ghp_old_leaked_token"));
    assert!(!result.new_text.contains("ghp_current_real_token"));
}

#[test]
fn test_placeholder_modes() {
    let env = "PORT=3000\nJWT_SECRET=dev-only-jwt-secret-0123456789abcdef\n";
    let example = "PORT=YOUR_PORT\n";
    assert!(build(example, env, "key", true, false)
        .new_text
        .contains("JWT_SECRET=YOUR_JWT_SECRET\n"));
    assert!(build(example, env, "empty", true, false)
        .new_text
        .contains("JWT_SECRET=\"\"\n"));
    assert!(build(example, env, "angle", true, false)
        .new_text
        .contains("JWT_SECRET=<required>\n"));
    assert!(build(example, env, "auto", true, false)
        .new_text
        .contains("JWT_SECRET=YOUR_JWT_SECRET\n"));
}

#[test]
fn test_no_keep_comments_strips_comment_lines() {
    let result = build(EXAMPLE, ENV, "auto", false, false);
    assert!(!result.new_text.contains("# Copy me to .env"));
    assert!(!result.new_text.contains("# Application"));
    assert!(result.new_text.contains("APP_NAME=YOUR_APP_NAME"));
}

#[test]
fn test_prune_removes_keys_only_in_example() {
    let result = build(EXAMPLE, ENV, "auto", true, true);
    assert_eq!(result.removed, vec!["OPTIONAL_ANALYTICS_KEY"]);
    assert!(!result.new_text.contains("OPTIONAL_ANALYTICS_KEY"));
    assert!(result.new_text.contains("APP_NAME=YOUR_APP_NAME"));
}

#[test]
fn test_empty_example_file_gets_every_env_key() {
    let result = build(
        "",
        "APP_NAME=acme-docs\nPORT=3000\nDEBUG=true\n",
        "auto",
        true,
        false,
    );
    assert_eq!(result.added, vec!["APP_NAME", "PORT", "DEBUG"]);
    assert_eq!(
        result.new_text,
        "APP_NAME=YOUR_APP_NAME\nPORT=8080\nDEBUG=true\n"
    );
}

#[test]
fn test_output_always_ends_with_single_newline() {
    let result = build("B=2", "A=1\n", "auto", true, false);
    assert!(result.new_text.ends_with('\n'));
    assert!(!result.new_text.ends_with("\n\n"));
}

#[test]
fn test_duplicate_key_in_example_is_processed_once() {
    let example = "A=YOUR_A\nA=YOUR_A_AGAIN\n";
    let result = build(example, "A=hello\n", "auto", true, false);
    assert!(result.added.is_empty());
    assert_eq!(result.new_text, example);
}

#[test]
fn test_dry_run_and_applied_summaries() {
    let result = build(EXAMPLE, ENV, "auto", true, false);
    let dry = render_sync_summary(&result, false, ".env.example");
    assert!(dry.contains("dry-run"));
    assert!(dry.contains("--write"));
    assert!(dry.contains("STRIPE_API_KEY"));
    assert!(dry.contains("SMTP_PASSWORD"));
    for secret in SECRETS {
        assert!(!dry.contains(secret), "{secret}");
    }
    let applied = render_sync_summary(&result, true, ".env.example");
    assert!(applied.starts_with("env-example-sync: wrote .env.example"));
    assert!(!applied.contains("dry-run"));
}

#[test]
fn test_no_change_summary() {
    let result = build("A=YOUR_A\n", "A=1\n", "auto", true, false);
    let summary = render_sync_summary(&result, false, ".env.example");
    assert!(summary.contains("no changes"));
}

#[test]
fn test_invalid_example_is_an_error() {
    let err = build_synced_example(
        "BAD LINE\n",
        &parse_env("A=1\n").unwrap(),
        "auto",
        true,
        false,
    )
    .unwrap_err();
    assert!(err.to_string().contains("line 1"));
}
