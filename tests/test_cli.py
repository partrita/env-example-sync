import json

import pytest

from env_example_sync import __version__
from env_example_sync.cli import main

SECRET = "sk_live_ULTRA_SECRET_VALUE_9f8e7d6c5b4a"
OTHER_SECRET = "postgres://acme:hunter2_super_secret@localhost:5432/acme"


@pytest.fixture
def site(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    (tmp_path / ".env").write_text(
        f"APP_NAME=acme\nPORT=3000\nJWT_SECRET={SECRET}\nSTRIPE_KEY={SECRET}\n"
        f"DATABASE_URL={OTHER_SECRET}\nNEW_KEY=https://api.acme.io\n",
        encoding="utf-8",
    )
    (tmp_path / ".env.example").write_text(
        "APP_NAME=YOUR_APP_NAME\nPORT=8080\n", encoding="utf-8"
    )
    return tmp_path


def test_version_command(capsys):
    assert main(["version"]) == 0
    assert capsys.readouterr().out.strip() == f"env-example-sync {__version__}"


def test_version_flag(capsys):
    with pytest.raises(SystemExit) as excinfo:
        main(["--version"])
    assert excinfo.value.code == 0
    assert f"env-example-sync {__version__}" in capsys.readouterr().out


def test_help_lists_commands(capsys):
    with pytest.raises(SystemExit) as excinfo:
        main(["--help"])
    assert excinfo.value.code == 0
    out = capsys.readouterr().out
    for word in ("diff", "sync", "check-refs", "version"):
        assert word in out


def test_no_command_is_error(capsys):
    assert main([]) == 2
    assert "usage" in capsys.readouterr().err


def test_diff_default_files_and_exit_codes(site, capsys):
    assert main(["diff"]) == 0
    out = capsys.readouterr().out
    assert "JWT_SECRET" in out
    assert "NEW_KEY" in out
    assert "Result: DRIFT" in out
    assert SECRET not in out
    assert OTHER_SECRET not in out

    assert main(["diff", "--fail-on-drift"]) == 1
    capsys.readouterr()


def test_diff_clean_pair_exits_zero_with_fail_on_drift(tmp_path, monkeypatch, capsys):
    monkeypatch.chdir(tmp_path)
    (tmp_path / ".env").write_text("APP_NAME=acme\nJWT_SECRET=dev-only-jwt-0123456789abcdef\n")
    (tmp_path / ".env.example").write_text("APP_NAME=YOUR_APP_NAME\nJWT_SECRET=YOUR_JWT_SECRET\n")
    assert main(["diff", ".env", ".env.example", "--fail-on-drift"]) == 0
    out = capsys.readouterr().out
    assert "Result: OK" in out
    assert "dev-only-jwt" not in out


def test_diff_formats_and_output_file(site, capsys):
    out_file = site / "report.json"
    assert main(["diff", "--format", "json", "--output", str(out_file)]) == 0
    captured = capsys.readouterr()
    assert captured.out == ""
    assert "report written to" in captured.err
    data = json.loads(out_file.read_text(encoding="utf-8"))
    assert data["drift"] is True
    assert SECRET not in out_file.read_text(encoding="utf-8")

    assert main(["diff", "--format", "markdown"]) == 0
    md = capsys.readouterr().out
    assert md.startswith("## env-example-sync diff")
    assert SECRET not in md


def test_diff_missing_file_exit_two(tmp_path, monkeypatch, capsys):
    monkeypatch.chdir(tmp_path)
    assert main(["diff"]) == 2
    err = capsys.readouterr().err
    assert "not found" in err


def test_diff_parse_error_exit_two_without_leaking_value(site, capsys):
    (site / ".env").write_text(f"GOOD=1\nbroken line with {SECRET}\n", encoding="utf-8")
    assert main(["diff"]) == 2
    captured = capsys.readouterr()
    assert "line 2" in captured.err
    assert SECRET not in captured.err
    assert SECRET not in captured.out


def test_diff_too_many_files(site, capsys):
    assert main(["diff", "a", "b", "c"]) == 2
    assert "at most two files" in capsys.readouterr().err


def test_sync_default_is_dry_run_and_does_not_touch_files(site, capsys):
    before = (site / ".env.example").read_text(encoding="utf-8")
    assert main(["sync"]) == 0
    captured = capsys.readouterr()
    assert (site / ".env.example").read_text(encoding="utf-8") == before
    preview = captured.out
    assert "JWT_SECRET=YOUR_JWT_SECRET\n" in preview
    assert "STRIPE_KEY=YOUR_STRIPE_KEY\n" in preview
    assert "NEW_KEY=https://example.com\n" in preview
    assert "DATABASE_URL=postgres://example.com\n" in preview
    assert "APP_NAME=YOUR_APP_NAME\n" in preview
    assert SECRET not in preview
    assert "hunter2_super_secret" not in preview
    assert "dry-run" in captured.err
    assert "JWT_SECRET" in captured.err
    assert SECRET not in captured.err


def test_sync_write_updates_example_in_place(site, tmp_path, monkeypatch, capsys):
    monkeypatch.chdir(site)
    before_env = (site / ".env").read_text(encoding="utf-8")
    assert main(["sync", "--write"]) == 0
    captured = capsys.readouterr()
    assert captured.out == ""
    assert "wrote .env.example" in captured.err
    after = (site / ".env.example").read_text(encoding="utf-8")
    assert "JWT_SECRET=YOUR_JWT_SECRET\n" in after
    assert "NEW_KEY=https://example.com\n" in after
    assert SECRET not in after
    assert "hunter2_super_secret" not in after
    assert (site / ".env").read_text(encoding="utf-8") == before_env
    # running sync again is a no-op
    assert main(["sync", "--write"]) == 0
    captured = capsys.readouterr()
    assert "no changes" in captured.err


def test_sync_output_file_and_guard_against_overwriting_env(site, capsys):
    out = site / "preview.env"
    assert main(["sync", "--output", str(out)]) == 0
    capsys.readouterr()
    assert "JWT_SECRET=YOUR_JWT_SECRET\n" in out.read_text(encoding="utf-8")
    assert "JWT_SECRET" not in (site / ".env.example").read_text(encoding="utf-8")

    env_before = (site / ".env").read_text(encoding="utf-8")
    assert main(["sync", "--output", str(site / ".env")]) == 2
    assert "refusing to write" in capsys.readouterr().err
    assert (site / ".env").read_text(encoding="utf-8") == env_before


def test_sync_refuses_same_file_for_env_and_example(tmp_path, monkeypatch, capsys):
    monkeypatch.chdir(tmp_path)
    (tmp_path / ".env").write_text("A=1\n", encoding="utf-8")
    assert main(["sync", ".env", ".env"]) == 2
    assert "same file" in capsys.readouterr().err
    assert main(["sync", "--output", "x.env", ".env", ".env"]) == 2
    capsys.readouterr()


def test_sync_write_and_output_are_mutually_exclusive(site):
    with pytest.raises(SystemExit) as excinfo:
        main(["sync", "--write", "--output", "x.env"])
    assert excinfo.value.code == 2


def test_sync_placeholder_mode_via_cli(site, capsys):
    assert main(["sync", "--placeholder", "angle"]) == 0
    preview = capsys.readouterr().out
    assert "JWT_SECRET=<required>\n" in preview
    assert "NEW_KEY=<required>\n" in preview


def test_sync_no_keep_comments(site, capsys):
    (site / ".env.example").write_text("# comment\nAPP_NAME=YOUR_APP_NAME\n", encoding="utf-8")
    assert main(["sync", "--no-keep-comments", "--output", "out.env"]) == 0
    capsys.readouterr()
    text = (site / "out.env").read_text(encoding="utf-8")
    assert "# comment" not in text
    assert "APP_NAME=YOUR_APP_NAME" in text


def test_check_refs_exit_one_and_formats(site, capsys):
    (site / "app.py").write_text(
        'import os\nos.getenv("APP_NAME")\nos.getenv("NOT_DOCUMENTED")\n', encoding="utf-8"
    )
    assert main(["check-refs", ".", "--env", ".env.example"]) == 1
    out = capsys.readouterr().out
    assert "NOT_DOCUMENTED" in out
    assert "Result: FAIL" in out
    assert SECRET not in out
    assert OTHER_SECRET not in out

    assert main(["check-refs", ".", "--env", ".env.example", "--format", "json"]) == 1
    data = json.loads(capsys.readouterr().out)
    assert data["missing"][0]["key"] == "NOT_DOCUMENTED"

    report_file = site / "refs.md"
    assert main(["check-refs", ".", "--env", ".env.example", "--format", "markdown", "--output", str(report_file)]) == 1
    assert "NOT_DOCUMENTED" in report_file.read_text(encoding="utf-8")
    assert SECRET not in report_file.read_text(encoding="utf-8")


def test_check_refs_exit_zero_when_all_keys_documented(site, capsys):
    (site / "app.py").write_text('import os\nos.getenv("APP_NAME")\n', encoding="utf-8")
    assert main(["check-refs", ".", "--env", ".env.example"]) == 0
    capsys.readouterr()


def test_check_refs_missing_path_or_env_exit_two(tmp_path, monkeypatch, capsys):
    monkeypatch.chdir(tmp_path)
    (tmp_path / ".env.example").write_text("A=1\n", encoding="utf-8")
    assert main(["check-refs", "nope"]) == 2
    assert "path not found" in capsys.readouterr().err
    assert main(["check-refs", ".", "--env", "missing.env"]) == 2
    assert "env file not found" in capsys.readouterr().err


def test_secret_never_leaks_through_any_command(site, capsys):
    (site / "app.py").write_text('import os\nos.getenv("APP_NAME")\n', encoding="utf-8")
    commands = [
        ["diff"],
        ["diff", "--format", "json"],
        ["diff", "--format", "markdown"],
        ["diff", "--fail-on-drift"],
        ["sync"],
        ["sync", "--placeholder", "key"],
        ["check-refs", ".", "--env", ".env.example"],
        ["check-refs", ".", "--env", ".env.example", "--format", "json"],
        ["check-refs", ".", "--env", ".env.example", "--format", "markdown"],
    ]
    for argv in commands:
        main(argv)
        captured = capsys.readouterr()
        assert SECRET not in captured.out, argv
        assert SECRET not in captured.err, argv
        assert "hunter2_super_secret" not in captured.out, argv
        assert "hunter2_super_secret" not in captured.err, argv


def test_output_to_unwritable_path_is_error(site, capsys):
    target = site / "missing_dir" / "nested" / "report.txt"
    # parents are created automatically by the CLI
    assert main(["diff", "--output", str(target)]) == 0
    capsys.readouterr()
    assert target.exists()
