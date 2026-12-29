import json

import pytest

from env_example_sync.errors import EnvSyncError
from env_example_sync.refs import (
    check_refs,
    collect_files,
    render_refs,
    scan_text,
    strip_comments,
)

ENV_TEXT = """\
APP_NAME=YOUR_APP_NAME
PORT=8080
DEBUG=false
DATABASE_URL=postgres://user:password@localhost:5432/acme
JWT_SECRET=YOUR_JWT_SECRET
SMTP_PASSWORD=YOUR_SMTP_PASSWORD
UNUSED_KEY=YOUR_UNUSED_KEY
"""


def keys_of(text: str, lang: str) -> list[str]:
    hits, _ = scan_text(text, "file", lang)
    return sorted({h.key for h in hits})


def test_python_patterns():
    code = """\
import os
a = os.getenv("APP_NAME")
b = os.getenv('PORT', "3000")
c = os.environ.get("DATABASE_URL")
d = os.environ["JWT_SECRET"]
e = os.environ.setdefault("SET_DEFAULT_KEY", "x")
f = os.environ.pop("POP_KEY", None)
g = os.getenv("MISSING_KEY")
"""
    assert keys_of(code, "py") == [
        "APP_NAME",
        "DATABASE_URL",
        "JWT_SECRET",
        "MISSING_KEY",
        "POP_KEY",
        "PORT",
        "SET_DEFAULT_KEY",
    ]


def test_python_from_import_forms():
    code = 'from os import getenv, environ\nx = getenv("FROM_IMPORT")\ny = environ.get("ENV_GET")\nz = environ["ENV_ITEM"]\n'
    assert keys_of(code, "py") == ["ENV_GET", "ENV_ITEM", "FROM_IMPORT"]


def test_python_comments_are_skipped():
    code = """\
# os.getenv("COMMENTED_KEY")
x = 1  # os.environ["INLINE_COMMENT_KEY"]
y = os.getenv("REAL_KEY")  # trailing comment
\"\"\"
not a comment: os.getenv("DOCSTRING_KEY")
\"\"\"
"""
    assert keys_of(code, "py") == ["DOCSTRING_KEY", "REAL_KEY"]


def test_python_dynamic_references_counted():
    code = """\
import os
name = "X"
a = os.getenv(name)
b = os.getenv(f"PREFIX_{name}")
c = os.environ.get(f"OTHER_{name}")
"""
    hits, dynamic = scan_text(code, "f.py", "py")
    assert hits == []
    assert dynamic == 3


def test_js_patterns_and_destructuring():
    code = """\
const a = process.env.API_BASE;
const b = process.env["NODE_ENV"];
const c = process.env['SECRET_TOKEN'];
const d = import.meta.env.VITE_API_URL;
const e = Deno.env.get("DENO_KEY");
const { FROM_DESTRUCTURE, RENAMED: localName, WITH_DEFAULT = "x" } = process.env;
const { ...rest } = process.env;
// process.env.COMMENTED_JS
/* process.env.BLOCK_COMMENT_JS */
"""
    assert keys_of(code, "js") == [
        "API_BASE",
        "DENO_KEY",
        "FROM_DESTRUCTURE",
        "NODE_ENV",
        "RENAMED",
        "SECRET_TOKEN",
        "VITE_API_URL",
        "WITH_DEFAULT",
    ]


def test_js_dynamic_counted():
    code = "const k = 'X';\nconst v = process.env[k];\nconst w = process.env[`P_${k}`];\n"
    hits, dynamic = scan_text(code, "a.js", "js")
    assert hits == []
    assert dynamic == 2


def test_go_ruby_php_java_patterns():
    assert keys_of('x := os.Getenv("GO_KEY")\ny, ok := os.LookupEnv("GO_LOOKUP")\n', "go") == [
        "GO_KEY",
        "GO_LOOKUP",
    ]
    assert keys_of('a = ENV["RB_KEY"]\nb = ENV.fetch("RB_FETCH")\n', "rb") == ["RB_FETCH", "RB_KEY"]
    assert keys_of('<?php\n$a = getenv("PHP_KEY");\n$b = $_ENV["PHP_ENV"];\n', "php") == [
        "PHP_ENV",
        "PHP_KEY",
    ]
    assert keys_of('String a = System.getenv("JAVA_KEY");\n', "jvm") == ["JAVA_KEY"]


def test_shell_patterns_skip_builtins_and_assigned_vars():
    code = """\
#!/usr/bin/env bash
set -euo pipefail
BIN="${APP_BIN:-python3}"
export LOCAL_SETTING=1
echo "home is $HOME and path ${PATH}"
echo "${APP_NAME} ${APP_MODE:-dev} ${LOCAL_SETTING} ${BIN}"
# echo "${COMMENTED_SHELL}"
"""
    assert keys_of(code, "sh") == ["APP_BIN", "APP_MODE", "APP_NAME"]


def test_strip_comments_keeps_offsets():
    text = "a = 1  # note\nb = 2\n"
    cleaned_py = strip_comments(text, "py")
    assert len(cleaned_py) == len(text)
    assert cleaned_py.count("\n") == text.count("\n")
    assert "note" not in cleaned_py

    js = "x = 1; // trailing\n/* block\ncomment */\ny = 2;\n"
    cleaned_js = strip_comments(js, "js")
    assert len(cleaned_js) == len(js)
    assert cleaned_js.count("\n") == js.count("\n")
    assert "trailing" not in cleaned_js
    assert "block" not in cleaned_js
    assert "y = 2;" in cleaned_js


def test_line_numbers_are_reported():
    code = "import os\n\nx = 1\ny = os.getenv('LINE_FOUR')\n"
    hits, _ = scan_text(code, "app.py", "py")
    assert len(hits) == 1
    assert hits[0].key == "LINE_FOUR"
    assert hits[0].line == 4
    assert hits[0].file == "app.py"


def test_check_refs_directory_scan(tmp_path):
    (tmp_path / "src").mkdir()
    (tmp_path / "src" / "app.py").write_text(
        'import os\nos.getenv("APP_NAME")\nos.getenv("MISSING_ONE")\n', encoding="utf-8"
    )
    (tmp_path / "src" / "web.ts").write_text("const a = process.env.MISSING_JS;\n", encoding="utf-8")
    (tmp_path / "node_modules").mkdir()
    (tmp_path / "node_modules" / "lib.js").write_text("process.env.IGNORED_VENDOR;\n", encoding="utf-8")
    (tmp_path / ".hidden").mkdir()
    (tmp_path / ".hidden" / "x.py").write_text('os.getenv("IGNORED_HIDDEN")\n', encoding="utf-8")
    (tmp_path / "notes.txt").write_text("os.getenv('IGNORED_TXT')\n", encoding="utf-8")
    env_file = tmp_path / ".env.example"
    env_file.write_text(ENV_TEXT, encoding="utf-8")

    report = check_refs(tmp_path, env_file)
    assert report.files_scanned == 2
    assert report.missing == ["MISSING_JS", "MISSING_ONE"]
    assert report.unused == [
        "DATABASE_URL",
        "DEBUG",
        "JWT_SECRET",
        "PORT",
        "SMTP_PASSWORD",
        "UNUSED_KEY",
    ]
    assert report.passed is False
    assert report.references["MISSING_ONE"] == [(str(tmp_path / "src" / "app.py"), 3)]


def test_check_refs_single_file_path(tmp_path):
    app = tmp_path / "app.py"
    app.write_text('import os\nos.getenv("APP_NAME")\n', encoding="utf-8")
    env_file = tmp_path / ".env.example"
    env_file.write_text(ENV_TEXT, encoding="utf-8")
    report = check_refs(app, env_file)
    assert report.files_scanned == 1
    assert report.missing == []
    assert report.passed is True


def test_check_refs_missing_path_and_env_raise(tmp_path):
    with pytest.raises(EnvSyncError):
        check_refs(tmp_path / "nope", tmp_path / ".env.example")
    app = tmp_path / "app.py"
    app.write_text("x = 1\n", encoding="utf-8")
    with pytest.raises(EnvSyncError):
        check_refs(app, tmp_path / "missing.env")


def test_collect_files_skips_vendor_dirs(tmp_path):
    for name in ("keep.py", "skip.txt"):
        (tmp_path / name).write_text("", encoding="utf-8")
    for skipped in (".git", "node_modules", ".venv", "dist", "build", "__pycache__"):
        (tmp_path / skipped).mkdir()
        (tmp_path / skipped / "inner.py").write_text("", encoding="utf-8")
    names = [p.name for p in collect_files(tmp_path)]
    assert names == ["keep.py"]


def test_render_refs_text_markdown_json_never_print_env_values(tmp_path):
    (tmp_path / "app.py").write_text(
        'import os\nos.getenv("APP_NAME")\nos.getenv("MISSING_KEY")\n', encoding="utf-8"
    )
    env_file = tmp_path / ".env.example"
    env_file.write_text(ENV_TEXT, encoding="utf-8")
    report = check_refs(tmp_path, env_file)

    for fmt in ("text", "markdown", "json"):
        rendered = render_refs(report, fmt)
        assert "YOUR_APP_NAME" not in rendered
        assert "YOUR_SMTP_PASSWORD" not in rendered
        assert "postgres://user:password" not in rendered
        assert "MISSING_KEY" in rendered

    data = json.loads(render_refs(report, "json"))
    assert data["mode"] == "check-refs"
    assert data["passed"] is False
    assert data["unique_keys"] == 2
    assert data["missing"][0]["key"] == "MISSING_KEY"
    assert data["missing"][0]["suggestion"] == "MISSING_KEY=YOUR_MISSING_KEY"
    assert data["unused"] == sorted(report.unused)
    md = render_refs(report, "markdown")
    assert "| Key | Where | Suggested placeholder |" in md
    assert "`MISSING_KEY=YOUR_MISSING_KEY`" in md
    text = render_refs(report, "text")
    assert "Result: FAIL" in text
    assert "MISSING" in text
