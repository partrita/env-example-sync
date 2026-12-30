//! Diff report classification, rendering and JSON tests (ported from pytest).

use env_example_sync::diffing::{diff_env, render_diff, DiffReport};
use env_example_sync::json;
use env_example_sync::parser::parse_env;

const ENV: &str = "\
APP_NAME=acme-docs
PORT=3000
DEBUG=true
DATABASE_URL=postgres://acme:localdevpw@localhost:5432/acme
JWT_SECRET=dev-only-jwt-secret-do-not-use-0123456789abcdef
STRIPE_API_KEY=sk_test_demo_not_a_real_key_000000000000
SMTP_PASSWORD=dev-only-smtp-password
FEATURE_NEW_UI=true
LOG_LEVEL=debug
LOG_LEVEL=info
";

const EXAMPLE: &str = "\
APP_NAME=YOUR_APP_NAME
PORT=8080
DEBUG=false
DATABASE_URL=postgres://user:password@localhost:5432/acme
JWT_SECRET=YOUR_JWT_SECRET
SMTP_PASSWORD=dev-only-smtp-password
LOG_LEVEL=info
OPTIONAL_ANALYTICS_KEY=YOUR_OPTIONAL_ANALYTICS_KEY
";

const SECRET_VALUES: [&str; 4] = [
    "localdevpw",
    "dev-only-jwt-secret-do-not-use-0123456789abcdef",
    "sk_test_demo_not_a_real_key_000000000000",
    "dev-only-smtp-password",
];

fn build_report() -> DiffReport {
    diff_env(
        &parse_env(ENV).unwrap(),
        &parse_env(EXAMPLE).unwrap(),
        ".env",
        ".env.example",
    )
}

fn finding<'a>(report: &'a DiffReport, key: &str) -> &'a env_example_sync::diffing::Finding {
    report.findings.iter().find(|f| f.key == key).unwrap()
}

#[test]
fn test_finding_classification_and_counts() {
    let report = build_report();
    assert_eq!(
        finding(&report, "STRIPE_API_KEY").status,
        "missing_in_example"
    );
    assert_eq!(finding(&report, "STRIPE_API_KEY").severity, "drift");
    assert_eq!(finding(&report, "STRIPE_API_KEY").value_type, "token");
    assert_eq!(
        finding(&report, "FEATURE_NEW_UI").status,
        "missing_in_example"
    );
    assert_eq!(finding(&report, "FEATURE_NEW_UI").value_type, "bool");
    assert_eq!(finding(&report, "SMTP_PASSWORD").status, "same_value");
    assert_eq!(finding(&report, "SMTP_PASSWORD").severity, "drift");
    assert_eq!(
        finding(&report, "OPTIONAL_ANALYTICS_KEY").status,
        "extra_in_example"
    );
    assert_eq!(finding(&report, "OPTIONAL_ANALYTICS_KEY").severity, "info");
    assert_eq!(finding(&report, "LOG_LEVEL").status, "duplicate_in_env");
    assert_eq!(finding(&report, "LOG_LEVEL").severity, "warn");
    let counts: Vec<(&str, i64)> = report.counts.clone();
    assert_eq!(
        counts,
        vec![
            ("env_keys", 9),
            ("example_keys", 8),
            ("in_sync", 6),
            ("missing_in_example", 2),
            ("extra_in_example", 1),
            ("same_value", 1),
            ("example_looks_like_secret", 0),
            ("duplicate_in_env", 1),
            ("duplicate_in_example", 0),
            ("drift", 3),
            ("warnings", 1),
            ("info", 1),
        ]
    );
    assert!(report.drift());
    assert!(!report.passed());
}

#[test]
fn test_findings_sorted_by_severity_then_status_then_key() {
    let report = build_report();
    let severities: Vec<&str> = report
        .findings
        .iter()
        .map(|f| f.severity.as_str())
        .collect();
    let mut sorted = severities.clone();
    sorted.sort_by_key(|s| match *s {
        "drift" => 0,
        "warn" => 1,
        _ => 2,
    });
    assert_eq!(severities, sorted);
    let drift_keys: Vec<&str> = report
        .findings
        .iter()
        .filter(|f| f.severity == "drift")
        .map(|f| f.key.as_str())
        .collect();
    assert_eq!(
        drift_keys,
        vec!["FEATURE_NEW_UI", "STRIPE_API_KEY", "SMTP_PASSWORD"]
    );
}

#[test]
fn test_extra_in_example_alone_is_not_drift() {
    let report = diff_env(
        &parse_env("APP_NAME=acme\n").unwrap(),
        &parse_env("APP_NAME=YOUR_APP_NAME\nUNUSED_KEY=YOUR_UNUSED_KEY\n").unwrap(),
        ".env",
        ".env.example",
    );
    let statuses: Vec<&str> = report.findings.iter().map(|f| f.status.as_str()).collect();
    assert_eq!(statuses, vec!["extra_in_example"]);
    assert!(!report.drift());
    assert!(report.passed());
}

#[test]
fn test_clean_pair_has_no_findings() {
    let report = diff_env(
        &parse_env("APP_NAME=acme\nPORT=3000\nJWT_SECRET=dev-only-jwt-secret-0123456789abcdef\n")
            .unwrap(),
        &parse_env("APP_NAME=YOUR_APP_NAME\nPORT=8080\nJWT_SECRET=YOUR_JWT_SECRET\n").unwrap(),
        ".env",
        ".env.example",
    );
    assert!(report.findings.is_empty());
    assert_eq!(report.count("in_sync"), 3);
    assert!(!report.drift());
    assert!(render_diff(&report, "text").contains("Result: OK"));
}

#[test]
fn test_example_looks_like_secret_is_warning_not_drift() {
    let report = diff_env(
        &parse_env("TOKEN_A=YOUR_TOKEN_A\n").unwrap(),
        &parse_env("TOKEN_A=ghp_1234567890abcdefghijklmnop\n").unwrap(),
        ".env",
        ".env.example",
    );
    let statuses: Vec<&str> = report.findings.iter().map(|f| f.status.as_str()).collect();
    assert_eq!(statuses, vec!["example_looks_like_secret"]);
    assert_eq!(report.findings[0].severity, "warn");
    assert!(!report.drift());
}

#[test]
fn test_duplicate_in_example_is_warning() {
    let report = diff_env(
        &parse_env("A=1\n").unwrap(),
        &parse_env("A=YOUR_A\nA=YOUR_A_AGAIN\n").unwrap(),
        ".env",
        ".env.example",
    );
    assert!(report
        .findings
        .iter()
        .any(|f| f.status == "duplicate_in_example"));
    assert_eq!(report.count("duplicate_in_example"), 1);
}

#[test]
fn test_render_text_never_contains_values() {
    let text = render_diff(&build_report(), "text");
    for secret in SECRET_VALUES {
        assert!(!text.contains(secret), "{secret}");
    }
    assert!(text.contains("STRIPE_API_KEY"));
    assert!(text.contains("SMTP_PASSWORD"));
    assert!(text.contains("DRIFT"));
    assert!(text.contains("Result: DRIFT"));
}

#[test]
fn test_render_markdown_structure_and_no_values() {
    let md = render_diff(&build_report(), "markdown");
    for secret in SECRET_VALUES {
        assert!(!md.contains(secret), "{secret}");
    }
    assert!(md.starts_with("## env-example-sync diff"));
    assert!(md.contains("| Severity | Status | Key | Type | Detail |"));
    assert!(md.contains("`SMTP_PASSWORD`"));
}

#[test]
fn test_render_json_structure_and_no_values() {
    let raw = render_diff(&build_report(), "json");
    for secret in SECRET_VALUES {
        assert!(!raw.contains(secret), "{secret}");
    }
    let data = json::parse(&raw).unwrap();
    assert_eq!(data.get("tool").unwrap().as_str(), Some("env-example-sync"));
    assert_eq!(data.get("mode").unwrap().as_str(), Some("diff"));
    assert_eq!(data.get("drift").unwrap(), &json::JsonValue::Bool(true));
    assert_eq!(data.get("passed").unwrap(), &json::JsonValue::Bool(false));
    assert_eq!(
        data.get("counts").unwrap().get("drift").unwrap(),
        &json::JsonValue::Int(3)
    );
    let findings = data.get("findings").unwrap().as_array().unwrap();
    let mut statuses: Vec<String> = findings
        .iter()
        .map(|f| f.get("status").unwrap().as_str().unwrap().to_string())
        .collect();
    statuses.sort();
    statuses.dedup();
    assert_eq!(
        statuses,
        vec![
            "duplicate_in_env",
            "extra_in_example",
            "missing_in_example",
            "same_value"
        ]
    );
    for finding in findings {
        let keys: Vec<&str> = finding
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(
            keys,
            vec!["key", "status", "severity", "value_type", "detail"]
        );
    }
}

#[test]
fn test_render_unknown_format_falls_back_to_text() {
    let report = build_report();
    assert_eq!(render_diff(&report, "weird"), render_diff(&report, "text"));
}

#[test]
fn test_findings_for_dotted_and_dashed_keys() {
    let report = diff_env(
        &parse_env("DOTTED.KEY=1\nDASH-KEY=value\n").unwrap(),
        &parse_env("").unwrap(),
        ".env",
        ".env.example",
    );
    let keys: Vec<&str> = report.findings.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, vec!["DASH-KEY", "DOTTED.KEY"]);
}
