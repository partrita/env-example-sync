//! Value-shape inference, placeholder detection and placeholder generation tests.

use env_example_sync::infer::{
    infer_value_type, is_placeholder, is_secret_key, looks_like_token_value, looks_secret,
    make_placeholder,
};

#[test]
fn test_is_placeholder_true() {
    for value in [
        "",
        "   ",
        "YOUR_API_KEY",
        "your-token",
        "your api key",
        "<required>",
        "${API_KEY}",
        "{{ secret }}",
        "changeme",
        "CHANGE_ME",
        "example",
        "dummy",
        "sample",
        "test",
        "xxx",
        "****",
        "https://example.com",
        "postgres://user:pass@localhost:5432/db",
        "localhost",
        "dev@example.com",
    ] {
        assert!(is_placeholder(value), "expected placeholder: {value:?}");
    }
}

#[test]
fn test_is_placeholder_false() {
    for value in [
        "sk_live_51H7abc",
        "localdevpw",
        "hunter2",
        "production",
        "a1b2c3d4e5f6",
        "acme-docs",
        "8080",
        "true",
    ] {
        assert!(
            !is_placeholder(value),
            "expected not placeholder: {value:?}"
        );
    }
}

#[test]
fn test_infer_value_type() {
    let cases: &[(&str, &str, &str)] = &[
        ("", "", "empty"),
        ("DEBUG", "true", "bool"),
        ("DEBUG", "FALSE", "bool"),
        ("MODE", "on", "bool"),
        ("API_URL", "https://api.example.com", "url"),
        ("DATABASE_URL", "postgres://u:p@localhost:5432/db", "url"),
        ("CONTACT", "dev@example.com", "email"),
        ("CONFIG", "{\"a\": 1}", "json"),
        ("LIST", "[1, 2]", "json"),
        ("CERT_PATH", "/etc/ssl/cert.pem", "path"),
        ("CERT_PATH", "./certs/cert.pem", "path"),
        ("DATA_DIR", "~/data", "path"),
        ("PORT", "3000", "port"),
        ("SMTP_PORT", "587", "port"),
        ("PORT", "99999", "int"),
        ("PORT", "-5", "int"),
        ("WORKERS", "4", "int"),
        ("RATIO", "0.25", "float"),
        ("RATIO", ".5", "float"),
        ("REDIS_HOST", "localhost", "host"),
        ("API_HOST", "api.internal.example.com:8443", "host"),
        ("API_HOST", "127.0.0.1:80", "host"),
        ("APP_NAME", "acme-docs", "string"),
        (
            "JWT_SECRET",
            "dev-only-jwt-secret-do-not-use-0123456789abcdef",
            "token",
        ),
        ("SOME_KEY", "sk_live_51H7abcdef", "token"),
        ("WIN", "C:\\certs\\cert.pem", "path"),
    ];
    for (key, value, expected) in cases {
        assert_eq!(
            infer_value_type(key, value),
            *expected,
            "key={key} value={value:?}"
        );
    }
}

#[test]
fn test_is_secret_key_true() {
    for key in [
        "JWT_SECRET",
        "DB_PASSWORD",
        "STRIPE_API_KEY",
        "GITHUB_TOKEN",
        "OPENAI_API_KEY",
        "AUTH_SECRET",
    ] {
        assert!(is_secret_key(key), "{key}");
    }
}

#[test]
fn test_is_secret_key_false() {
    for key in [
        "APP_NAME",
        "PORT",
        "LOG_LEVEL",
        "SORT_KEY",
        "SMTP_HOST",
        "PUBLIC_URL",
        "KEY",
    ] {
        assert!(!is_secret_key(key), "{key}");
    }
}

#[test]
fn test_looks_like_token_value_true() {
    for value in [
        "sk_live_abcdefghijklmnop",
        "ghp_1234567890abcdefghij",
        "xoxb-1234567890-abcdef",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.signature_part_here",
        "AKIAIOSFODNN7EXAMPLE",
        "0123456789abcdef0123456789abcdef",
        "a9f8e7d6c5b4a3f2e1d0c9b8a7f6e5d4c3b2a1f0",
        "Ab3dE5fG7hI9jK1lM3nO5pQ7",
    ] {
        assert!(looks_like_token_value(value), "{value}");
    }
}

#[test]
fn test_looks_like_token_value_false() {
    for value in [
        "",
        "short",
        "acme-docs",
        "development",
        "https://example.com",
        "8080",
        "true",
        "YOUR_API_KEY",
    ] {
        assert!(!looks_like_token_value(value), "{value}");
    }
}

#[test]
fn test_looks_secret_uses_key_name_and_value_shape() {
    assert!(looks_secret("JWT_SECRET", "dev-only-smtp-password"));
    assert!(looks_secret(
        "DATABASE_URL",
        "postgres://acme:localdevpw@localhost:5432/acme"
    ));
    assert!(looks_secret("ANY", "sk_test_abcdefghijklmnop"));
    assert!(!looks_secret("APP_NAME", "acme-docs"));
    assert!(!looks_secret("PORT", "3000"));
    assert!(!looks_secret("JWT_SECRET", "YOUR_JWT_SECRET"));
    assert!(!looks_secret("JWT_SECRET", ""));
    assert!(!looks_secret(
        "DATABASE_URL",
        "postgres://user:password@localhost:5432/acme"
    ));
    assert!(!looks_secret("SMTP_PASSWORD", "changeme"));
}

#[test]
fn test_looks_secret_ignores_url_without_password() {
    assert!(!looks_secret(
        "DATABASE_URL",
        "postgres://user@localhost:5432/acme"
    ));
}

#[test]
fn test_make_placeholder_auto() {
    let cases: &[(&str, &str, &str)] = &[
        ("API_URL", "https://api.acme.io", "https://example.com"),
        ("WS_URL", "wss://socket.acme.io/ws", "wss://example.com"),
        ("PORT", "3000", "8080"),
        ("WORKERS", "4", "0"),
        ("RATIO", "0.25", "0.0"),
        ("DEBUG", "true", "true"),
        ("CONTACT", "dev@acme.io", "you@example.com"),
        ("CONFIG", "{\"a\": 1}", "{}"),
        ("LOG_DIR", "/var/log/acme", "/path/to/log-dir"),
        ("REDIS_HOST", "localhost", "localhost"),
        (
            "JWT_SECRET",
            "dev-only-jwt-secret-do-not-use-0123456789abcdef",
            "YOUR_JWT_SECRET",
        ),
        ("APP_NAME", "acme-docs", "YOUR_APP_NAME"),
        ("EMPTY", "", "YOUR_EMPTY"),
    ];
    for (key, value, expected) in cases {
        assert_eq!(
            make_placeholder(key, value, "auto").unwrap(),
            *expected,
            "{key}"
        );
    }
}

#[test]
fn test_make_placeholder_modes() {
    assert_eq!(
        make_placeholder("API_KEY", "sk_live_abc12345", "key").unwrap(),
        "YOUR_API_KEY"
    );
    assert_eq!(
        make_placeholder("API_KEY", "sk_live_abc12345", "empty").unwrap(),
        "\"\""
    );
    assert_eq!(
        make_placeholder("API_KEY", "sk_live_abc12345", "angle").unwrap(),
        "<required>"
    );
}

#[test]
fn test_make_placeholder_never_returns_the_secret_value() {
    let secret = "sk_live_51H7UNIQUE_SECRET_0000001111";
    for mode in ["auto", "key", "empty", "angle"] {
        let placeholder = make_placeholder("STRIPE_API_KEY", secret, mode).unwrap();
        assert!(!placeholder.contains(secret), "{mode}");
    }
}

#[test]
fn test_make_placeholder_rejects_unknown_mode() {
    let err = make_placeholder("KEY", "value", "weird").unwrap_err();
    assert_eq!(err, "unknown placeholder mode: 'weird'");
}
