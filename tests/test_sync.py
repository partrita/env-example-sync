from env_example_sync.parser import parse_env
from env_example_sync.syncing import build_synced_example, render_sync_summary

ENV = """\
APP_NAME=acme-docs
PORT=3000
DEBUG=true
LOG_LEVEL=info
DATABASE_URL=postgres://acme:localdevpw@localhost:5432/acme
JWT_SECRET=dev-only-jwt-secret-do-not-use-0123456789abcdef
STRIPE_API_KEY=sk_test_demo_not_a_real_key_000000000000
SMTP_PASSWORD=dev-only-smtp-password
FEATURE_NEW_UI=true
"""

EXAMPLE = """\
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
"""

SECRETS = [
    "localdevpw",
    "dev-only-jwt-secret-do-not-use-0123456789abcdef",
    "sk_test_demo_not_a_real_key_000000000000",
    "dev-only-smtp-password",
]


def test_appends_missing_keys_and_replaces_leaked_value():
    result = build_synced_example(EXAMPLE, parse_env(ENV))
    assert result.added == ["DATABASE_URL", "STRIPE_API_KEY", "FEATURE_NEW_UI"]
    assert result.replaced == ["SMTP_PASSWORD"]
    assert result.removed == []
    text = result.new_text
    # missing keys appended with inferred placeholders
    assert text.endswith(
        "OPTIONAL_ANALYTICS_KEY=YOUR_OPTIONAL_ANALYTICS_KEY\n"
        "DATABASE_URL=postgres://example.com\n"
        "STRIPE_API_KEY=YOUR_STRIPE_API_KEY\n"
        "FEATURE_NEW_UI=true\n"
    )
    # the leaked example value is replaced with a placeholder
    assert "SMTP_PASSWORD=YOUR_SMTP_PASSWORD\n" in text
    # comments and curated placeholder values are preserved
    assert "# Copy me to .env" in text
    assert "# Secrets" in text
    assert "APP_NAME=YOUR_APP_NAME\n" in text
    assert "PORT=8080\n" in text
    assert "DEBUG=false\n" in text
    # no real secret value ever lands in the generated file
    for secret in SECRETS:
        assert secret not in text


def test_curated_non_secret_example_values_are_kept():
    env = parse_env("LOG_LEVEL=debug\nENV=production\n")
    result = build_synced_example("LOG_LEVEL=info\nENV=development\n", env)
    assert result.added == []
    assert result.replaced == []
    assert result.new_text == "LOG_LEVEL=info\nENV=development\n"
    assert result.unchanged is True
    assert [e.value for e in parse_env(result.new_text).entries] == ["info", "development"]


def test_placeholder_like_values_are_kept_even_if_they_match():
    env = parse_env("APP_NAME=YOUR_APP_NAME\nSMTP_HOST=smtp.example.com\nEMPTY=\n")
    result = build_synced_example(
        "APP_NAME=YOUR_APP_NAME\nSMTP_HOST=smtp.example.com\nEMPTY=\n", env
    )
    assert result.added == []
    assert result.replaced == []
    assert result.kept == 3
    assert result.new_text == "APP_NAME=YOUR_APP_NAME\nSMTP_HOST=smtp.example.com\nEMPTY=\n"


def test_secret_looking_example_value_is_replaced_even_when_different_from_env():
    env = parse_env("GITHUB_TOKEN=ghp_current_real_token_1234567890\n")
    result = build_synced_example("GITHUB_TOKEN=ghp_old_leaked_token_1234567890\n", env)
    assert result.replaced == ["GITHUB_TOKEN"]
    assert result.new_text == "GITHUB_TOKEN=YOUR_GITHUB_TOKEN\n"
    assert "ghp_old_leaked_token" not in result.new_text
    assert "ghp_current_real_token" not in result.new_text


def test_placeholder_modes():
    env = parse_env("PORT=3000\nJWT_SECRET=dev-only-jwt-secret-0123456789abcdef\n")
    example = "PORT=YOUR_PORT\n"
    key_mode = build_synced_example(example, env, placeholder="key")
    assert "JWT_SECRET=YOUR_JWT_SECRET\n" in key_mode.new_text
    empty_mode = build_synced_example(example, env, placeholder="empty")
    assert 'JWT_SECRET=""\n' in empty_mode.new_text
    angle_mode = build_synced_example(example, env, placeholder="angle")
    assert "JWT_SECRET=<required>\n" in angle_mode.new_text
    auto_mode = build_synced_example(example, env, placeholder="auto")
    assert "JWT_SECRET=YOUR_JWT_SECRET\n" in auto_mode.new_text


def test_no_keep_comments_strips_comment_lines():
    result = build_synced_example(EXAMPLE, parse_env(ENV), keep_comments=False)
    assert "# Copy me to .env" not in result.new_text
    assert "# Application" not in result.new_text
    assert "APP_NAME=YOUR_APP_NAME" in result.new_text


def test_prune_removes_keys_only_in_example():
    result = build_synced_example(EXAMPLE, parse_env(ENV), prune=True)
    assert result.removed == ["OPTIONAL_ANALYTICS_KEY"]
    assert "OPTIONAL_ANALYTICS_KEY" not in result.new_text
    assert "APP_NAME=YOUR_APP_NAME" in result.new_text


def test_empty_example_file_gets_every_env_key():
    env = parse_env("APP_NAME=acme-docs\nPORT=3000\nDEBUG=true\n")
    result = build_synced_example("", env)
    assert result.added == ["APP_NAME", "PORT", "DEBUG"]
    assert result.new_text == "APP_NAME=YOUR_APP_NAME\nPORT=8080\nDEBUG=true\n"


def test_output_always_ends_with_single_newline():
    env = parse_env("A=1\n")
    result = build_synced_example("B=2", env)
    assert result.new_text.endswith("\n")
    assert not result.new_text.endswith("\n\n")


def test_duplicate_key_in_example_is_processed_once():
    env = parse_env("A=hello\n")
    example = "A=YOUR_A\nA=YOUR_A_AGAIN\n"
    result = build_synced_example(example, env)
    assert result.added == []
    assert result.new_text == example


def test_dry_run_and_applied_summaries():
    result = build_synced_example(EXAMPLE, parse_env(ENV))
    dry = render_sync_summary(result, applied=False, target=".env.example")
    assert "dry-run" in dry
    assert "--write" in dry
    assert "STRIPE_API_KEY" in dry
    assert "SMTP_PASSWORD" in dry
    for secret in SECRETS:
        assert secret not in dry
    applied = render_sync_summary(result, applied=True, target=".env.example")
    assert applied.startswith("env-example-sync: wrote .env.example")
    assert "dry-run" not in applied


def test_no_change_summary():
    result = build_synced_example("A=YOUR_A\n", parse_env("A=1\n"))
    summary = render_sync_summary(result, applied=False, target=".env.example")
    assert "no changes" in summary
