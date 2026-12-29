import pytest

from env_example_sync.infer import (
    infer_value_type,
    is_placeholder,
    is_secret_key,
    looks_like_token_value,
    looks_secret,
    make_placeholder,
)


@pytest.mark.parametrize(
    "value",
    [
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
    ],
)
def test_is_placeholder_true(value):
    assert is_placeholder(value) is True


@pytest.mark.parametrize(
    "value",
    [
        "sk_live_51H7abc",
        "localdevpw",
        "hunter2",
        "production",
        "a1b2c3d4e5f6",
        "acme-docs",
        "8080",
        "true",
    ],
)
def test_is_placeholder_false(value):
    assert is_placeholder(value) is False


@pytest.mark.parametrize(
    "key,value,expected",
    [
        ("", "", "empty"),
        ("DEBUG", "true", "bool"),
        ("DEBUG", "FALSE", "bool"),
        ("MODE", "on", "bool"),
        ("API_URL", "https://api.example.com", "url"),
        ("DATABASE_URL", "postgres://u:p@localhost:5432/db", "url"),
        ("CONTACT", "dev@example.com", "email"),
        ("CONFIG", '{"a": 1}', "json"),
        ("LIST", "[1, 2]", "json"),
        ("CERT_PATH", "/etc/ssl/cert.pem", "path"),
        ("CERT_PATH", "./certs/cert.pem", "path"),
        ("DATA_DIR", "~/data", "path"),
        ("PORT", "3000", "port"),
        ("SMTP_PORT", "587", "port"),
        ("PORT", "99999", "int"),
        ("WORKERS", "4", "int"),
        ("RATIO", "0.25", "float"),
        ("REDIS_HOST", "localhost", "host"),
        ("API_HOST", "api.internal.example.com:8443", "host"),
        ("APP_NAME", "acme-docs", "string"),
        ("JWT_SECRET", "dev-only-jwt-secret-do-not-use-0123456789abcdef", "token"),
        ("SOME_KEY", "sk_live_51H7abcdef", "token"),
    ],
)
def test_infer_value_type(key, value, expected):
    assert infer_value_type(key, value) == expected


@pytest.mark.parametrize(
    "key",
    ["JWT_SECRET", "DB_PASSWORD", "STRIPE_API_KEY", "GITHUB_TOKEN", "OPENAI_API_KEY", "AUTH_SECRET"],
)
def test_is_secret_key_true(key):
    assert is_secret_key(key) is True


@pytest.mark.parametrize(
    "key",
    ["APP_NAME", "PORT", "LOG_LEVEL", "SORT_KEY", "SMTP_HOST", "PUBLIC_URL"],
)
def test_is_secret_key_false(key):
    assert is_secret_key(key) is False


@pytest.mark.parametrize(
    "value",
    [
        "sk_live_abcdefghijklmnop",
        "ghp_1234567890abcdefghij",
        "xoxb-1234567890-abcdef",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.signature_part_here",
        "AKIAIOSFODNN7EXAMPLE",
        "0123456789abcdef0123456789abcdef",
        "a9f8e7d6c5b4a3f2e1d0c9b8a7f6e5d4c3b2a1f0",
    ],
)
def test_looks_like_token_value_true(value):
    assert looks_like_token_value(value) is True


@pytest.mark.parametrize(
    "value",
    ["", "short", "acme-docs", "development", "https://example.com", "8080", "true", "YOUR_API_KEY"],
)
def test_looks_like_token_value_false(value):
    assert looks_like_token_value(value) is False


def test_looks_secret_uses_key_name_and_value_shape():
    assert looks_secret("JWT_SECRET", "dev-only-smtp-password") is True
    assert looks_secret("DATABASE_URL", "postgres://acme:localdevpw@localhost:5432/acme") is True
    assert looks_secret("ANY", "sk_test_abcdefghijklmnop") is True
    assert looks_secret("APP_NAME", "acme-docs") is False
    assert looks_secret("PORT", "3000") is False
    assert looks_secret("JWT_SECRET", "YOUR_JWT_SECRET") is False
    assert looks_secret("JWT_SECRET", "") is False
    assert looks_secret("DATABASE_URL", "postgres://user:password@localhost:5432/acme") is False
    assert looks_secret("SMTP_PASSWORD", "changeme") is False


def test_looks_secret_ignores_url_without_password():
    assert looks_secret("DATABASE_URL", "postgres://user@localhost:5432/acme") is False


@pytest.mark.parametrize(
    "key,value,expected",
    [
        ("API_URL", "https://api.acme.io", "https://example.com"),
        ("WS_URL", "wss://socket.acme.io/ws", "wss://example.com"),
        ("PORT", "3000", "8080"),
        ("WORKERS", "4", "0"),
        ("RATIO", "0.25", "0.0"),
        ("DEBUG", "true", "true"),
        ("CONTACT", "dev@acme.io", "you@example.com"),
        ("CONFIG", '{"a": 1}', "{}"),
        ("LOG_DIR", "/var/log/acme", "/path/to/log-dir"),
        ("REDIS_HOST", "localhost", "localhost"),
        ("JWT_SECRET", "dev-only-jwt-secret-do-not-use-0123456789abcdef", "YOUR_JWT_SECRET"),
        ("APP_NAME", "acme-docs", "YOUR_APP_NAME"),
        ("EMPTY", "", "YOUR_EMPTY"),
    ],
)
def test_make_placeholder_auto(key, value, expected):
    assert make_placeholder(key, value, "auto") == expected


def test_make_placeholder_modes():
    assert make_placeholder("API_KEY", "sk_live_abc12345", "key") == "YOUR_API_KEY"
    assert make_placeholder("API_KEY", "sk_live_abc12345", "empty") == '""'
    assert make_placeholder("API_KEY", "sk_live_abc12345", "angle") == "<required>"


def test_make_placeholder_never_returns_the_secret_value():
    secret = "sk_live_51H7UNIQUE_SECRET_0000001111"
    for mode in ("auto", "key", "empty", "angle"):
        placeholder = make_placeholder("STRIPE_API_KEY", secret, mode)
        assert secret not in placeholder


def test_make_placeholder_rejects_unknown_mode():
    with pytest.raises(ValueError):
        make_placeholder("KEY", "value", "weird")
