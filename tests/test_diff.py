import json

from env_example_sync.diffing import diff_env, render_diff
from env_example_sync.parser import parse_env

ENV = """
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
"""

EXAMPLE = """
APP_NAME=YOUR_APP_NAME
PORT=8080
DEBUG=false
DATABASE_URL=postgres://user:password@localhost:5432/acme
JWT_SECRET=YOUR_JWT_SECRET
SMTP_PASSWORD=dev-only-smtp-password
LOG_LEVEL=info
OPTIONAL_ANALYTICS_KEY=YOUR_OPTIONAL_ANALYTICS_KEY
"""

SECRET_VALUES = [
    "localdevpw",
    "dev-only-jwt-secret-do-not-use-0123456789abcdef",
    "sk_test_demo_not_a_real_key_000000000000",
    "dev-only-smtp-password",
]


def build_report():
    return diff_env(parse_env(ENV), parse_env(EXAMPLE), ".env", ".env.example")


def test_finding_classification_and_counts():
    report = build_report()
    by_key = {f.key: f for f in report.findings}
    assert by_key["STRIPE_API_KEY"].status == "missing_in_example"
    assert by_key["STRIPE_API_KEY"].severity == "drift"
    assert by_key["STRIPE_API_KEY"].value_type == "token"
    assert by_key["FEATURE_NEW_UI"].status == "missing_in_example"
    assert by_key["FEATURE_NEW_UI"].value_type == "bool"
    assert by_key["SMTP_PASSWORD"].status == "same_value"
    assert by_key["SMTP_PASSWORD"].severity == "drift"
    assert by_key["OPTIONAL_ANALYTICS_KEY"].status == "extra_in_example"
    assert by_key["OPTIONAL_ANALYTICS_KEY"].severity == "info"
    assert by_key["LOG_LEVEL"].status == "duplicate_in_env"
    assert by_key["LOG_LEVEL"].severity == "warn"
    assert report.counts == {
        "env_keys": 9,
        "example_keys": 8,
        "in_sync": 6,
        "missing_in_example": 2,
        "extra_in_example": 1,
        "same_value": 1,
        "example_looks_like_secret": 0,
        "duplicate_in_env": 1,
        "duplicate_in_example": 0,
        "drift": 3,
        "warnings": 1,
        "info": 1,
    }
    assert report.drift is True
    assert report.passed is False


def test_findings_sorted_by_severity_then_status_then_key():
    report = build_report()
    severities = [f.severity for f in report.findings]
    assert severities == sorted(severities, key={"drift": 0, "warn": 1, "info": 2}.get)
    drift_keys = [f.key for f in report.findings if f.severity == "drift"]
    assert drift_keys == ["FEATURE_NEW_UI", "STRIPE_API_KEY", "SMTP_PASSWORD"]


def test_extra_in_example_alone_is_not_drift():
    env = parse_env("APP_NAME=acme\n")
    example = parse_env("APP_NAME=YOUR_APP_NAME\nUNUSED_KEY=YOUR_UNUSED_KEY\n")
    report = diff_env(env, example, ".env", ".env.example")
    assert [f.status for f in report.findings] == ["extra_in_example"]
    assert report.drift is False
    assert report.passed is True


def test_clean_pair_has_no_findings():
    env = parse_env("APP_NAME=acme\nPORT=3000\nJWT_SECRET=dev-only-jwt-secret-0123456789abcdef\n")
    example = parse_env("APP_NAME=YOUR_APP_NAME\nPORT=8080\nJWT_SECRET=YOUR_JWT_SECRET\n")
    report = diff_env(env, example, ".env", ".env.example")
    assert report.findings == []
    assert report.counts["in_sync"] == 3
    assert report.drift is False
    assert "Result: OK" in render_diff(report, "text")


def test_example_looks_like_secret_is_warning_not_drift():
    env = parse_env("TOKEN_A=YOUR_TOKEN_A\n")
    example = parse_env("TOKEN_A=ghp_1234567890abcdefghijklmnop\n")
    report = diff_env(env, example, ".env", ".env.example")
    assert [f.status for f in report.findings] == ["example_looks_like_secret"]
    assert report.findings[0].severity == "warn"
    assert report.drift is False


def test_duplicate_in_example_is_warning():
    env = parse_env("A=1\n")
    example = parse_env("A=YOUR_A\nA=YOUR_A_AGAIN\n")
    report = diff_env(env, example, ".env", ".env.example")
    statuses = {f.status for f in report.findings}
    assert "duplicate_in_example" in statuses
    assert report.counts["duplicate_in_example"] == 1


def test_render_text_never_contains_values():
    text = render_diff(build_report(), "text")
    for secret in SECRET_VALUES:
        assert secret not in text
    assert "STRIPE_API_KEY" in text
    assert "SMTP_PASSWORD" in text
    assert "DRIFT" in text
    assert "Result: DRIFT" in text


def test_render_markdown_structure_and_no_values():
    md = render_diff(build_report(), "markdown")
    for secret in SECRET_VALUES:
        assert secret not in md
    assert md.startswith("## env-example-sync diff")
    assert "| Severity | Status | Key | Type | Detail |" in md
    assert "`SMTP_PASSWORD`" in md


def test_render_json_structure_and_no_values():
    raw = render_diff(build_report(), "json")
    for secret in SECRET_VALUES:
        assert secret not in raw
    data = json.loads(raw)
    assert data["tool"] == "env-example-sync"
    assert data["mode"] == "diff"
    assert data["drift"] is True
    assert data["passed"] is False
    assert data["counts"]["drift"] == 3
    assert {f["status"] for f in data["findings"]} == {
        "missing_in_example",
        "same_value",
        "extra_in_example",
        "duplicate_in_env",
    }
    for finding in data["findings"]:
        assert set(finding) == {"key", "status", "severity", "value_type", "detail"}


def test_render_unknown_format_falls_back_to_text():
    assert render_diff(build_report(), "weird") == render_diff(build_report(), "text")
