import json
import os
import subprocess
import sys
from pathlib import Path

from env_example_sync.cli import main

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples"


def run_in_root(monkeypatch, argv):
    monkeypatch.chdir(ROOT)
    return main(argv)


def test_committed_outputs_match_fresh_runs(monkeypatch, capsys, tmp_path):
    env_file = "examples/.env.sample"
    example_file = "examples/.env.example.sample"

    assert run_in_root(monkeypatch, ["diff", env_file, example_file, "--fail-on-drift"]) == 1
    rendered = capsys.readouterr().out
    assert rendered == (EXAMPLES / "diff.txt").read_text(encoding="utf-8")

    assert run_in_root(monkeypatch, ["diff", env_file, example_file, "--format", "markdown"]) == 0
    assert capsys.readouterr().out == (EXAMPLES / "diff.md").read_text(encoding="utf-8")

    assert run_in_root(monkeypatch, ["diff", env_file, example_file, "--format", "json"]) == 0
    assert capsys.readouterr().out == (EXAMPLES / "diff.json").read_text(encoding="utf-8")

    assert run_in_root(monkeypatch, ["sync", env_file, example_file]) == 0
    captured = capsys.readouterr()
    assert captured.out == (EXAMPLES / "sync_preview.env").read_text(encoding="utf-8")
    assert "dry-run" in captured.err

    assert run_in_root(
        monkeypatch,
        ["check-refs", "examples/app.py", "--env", example_file],
    ) == 1
    assert capsys.readouterr().out == (EXAMPLES / "check_refs.txt").read_text(encoding="utf-8")


def test_demo_outputs_never_contain_demo_secrets():
    secrets = [
        "localdevpw",
        "0123456789abcdef",
        "dev-only-smtp-password",
        "sk_test_demo_not_a_real_key",
    ]
    for name in ("diff.txt", "diff.md", "diff.json", "sync_preview.env", "check_refs.txt"):
        text = (EXAMPLES / name).read_text(encoding="utf-8")
        for secret in secrets:
            assert secret not in text, f"{secret} leaked into examples/{name}"


def test_demo_numbers():
    data = json.loads((EXAMPLES / "diff.json").read_text(encoding="utf-8"))
    assert data["counts"]["drift"] == 3
    assert data["counts"]["missing_in_example"] == 2
    assert data["counts"]["same_value"] == 1
    assert data["counts"]["duplicate_in_env"] == 1
    assert data["counts"]["extra_in_example"] == 1
    assert data["drift"] is True
    refs = (EXAMPLES / "check_refs.txt").read_text(encoding="utf-8")
    assert "MISSING" in refs
    assert "FEATURE_NEW_UI" in refs
    assert "AWS_BUCKET" in refs
    assert "SENTRY_DSN" in refs
    assert "FASTAPI_WORKERS" in refs


def test_demo_sync_preview_fixes_the_expected_keys():
    preview = (EXAMPLES / "sync_preview.env").read_text(encoding="utf-8")
    assert "SMTP_PASSWORD=YOUR_SMTP_PASSWORD\n" in preview
    assert "STRIPE_API_KEY=YOUR_STRIPE_API_KEY\n" in preview
    assert "FEATURE_NEW_UI=true\n" in preview
    assert "# Application" in preview


def test_run_demo_script_is_executable_and_deterministic():
    script = EXAMPLES / "run_demo.sh"
    assert script.exists()
    result = subprocess.run(
        ["bash", str(script)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        timeout=120,
        env={**os.environ, "ENV_EXAMPLE_SYNC_BIN": f"{sys.executable} -m env_example_sync"},
    )
    assert result.returncode == 0, result.stderr
    assert "examples regenerated" in result.stdout
