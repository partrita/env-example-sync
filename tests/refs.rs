//! Source reference scanning tests ported from the pytest suite.

mod common;

use common::*;
use env_example_sync::json;
use env_example_sync::refs::{check_refs, collect_files, render_refs, scan_text, strip_comments};

const ENV_TEXT: &str = "\
APP_NAME=YOUR_APP_NAME
PORT=8080
DEBUG=false
DATABASE_URL=postgres://user:password@localhost:5432/acme
JWT_SECRET=YOUR_JWT_SECRET
SMTP_PASSWORD=YOUR_SMTP_PASSWORD
UNUSED_KEY=YOUR_UNUSED_KEY
";

fn keys_of(text: &str, lang: &str) -> Vec<String> {
    let (hits, _) = scan_text(text, "file", lang);
    let mut keys: Vec<String> = hits.into_iter().map(|h| h.key).collect();
    keys.sort();
    keys.dedup();
    keys
}

#[test]
fn test_python_patterns() {
    let code = "import os\n\
a = os.getenv(\"APP_NAME\")\n\
b = os.getenv('PORT', \"3000\")\n\
c = os.environ.get(\"DATABASE_URL\")\n\
d = os.environ[\"JWT_SECRET\"]\n\
e = os.environ.setdefault(\"SET_DEFAULT_KEY\", \"x\")\n\
f = os.environ.pop(\"POP_KEY\", None)\n\
g = os.getenv(\"MISSING_KEY\")\n";
    assert_eq!(
        keys_of(code, "py"),
        vec![
            "APP_NAME",
            "DATABASE_URL",
            "JWT_SECRET",
            "MISSING_KEY",
            "POP_KEY",
            "PORT",
            "SET_DEFAULT_KEY"
        ]
    );
}

#[test]
fn test_python_from_import_forms() {
    let code = "from os import getenv, environ\nx = getenv(\"FROM_IMPORT\")\ny = environ.get(\"ENV_GET\")\nz = environ[\"ENV_ITEM\"]\n";
    assert_eq!(
        keys_of(code, "py"),
        vec!["ENV_GET", "ENV_ITEM", "FROM_IMPORT"]
    );
}

#[test]
fn test_python_comments_are_skipped() {
    let code = "# os.getenv(\"COMMENTED_KEY\")\nx = 1  # os.environ[\"INLINE_COMMENT_KEY\"]\ny = os.getenv(\"REAL_KEY\")  # trailing comment\n\"\"\"\nnot a comment: os.getenv(\"DOCSTRING_KEY\")\n\"\"\"\n";
    assert_eq!(keys_of(code, "py"), vec!["DOCSTRING_KEY", "REAL_KEY"]);
}

#[test]
fn test_python_dynamic_references_counted() {
    let code = "import os\nname = \"X\"\na = os.getenv(name)\nb = os.getenv(f\"PREFIX_{name}\")\nc = os.environ.get(f\"OTHER_{name}\")\n";
    let (hits, dynamic) = scan_text(code, "f.py", "py");
    assert!(hits.is_empty());
    assert_eq!(dynamic, 3);
}

#[test]
fn test_js_patterns_and_destructuring() {
    let code = "const a = process.env.API_BASE;\n\
const b = process.env[\"NODE_ENV\"];\n\
const c = process.env['SECRET_TOKEN'];\n\
const d = import.meta.env.VITE_API_URL;\n\
const e = Deno.env.get(\"DENO_KEY\");\n\
const { FROM_DESTRUCTURE, RENAMED: localName, WITH_DEFAULT = \"x\" } = process.env;\n\
const { ...rest } = process.env;\n\
// process.env.COMMENTED_JS\n\
/* process.env.BLOCK_COMMENT_JS */\n";
    assert_eq!(
        keys_of(code, "js"),
        vec![
            "API_BASE",
            "DENO_KEY",
            "FROM_DESTRUCTURE",
            "NODE_ENV",
            "RENAMED",
            "SECRET_TOKEN",
            "VITE_API_URL",
            "WITH_DEFAULT"
        ]
    );
}

#[test]
fn test_js_dynamic_counted() {
    let code = "const k = 'X';\nconst v = process.env[k];\nconst w = process.env[`P_${k}`];\n";
    let (hits, dynamic) = scan_text(code, "a.js", "js");
    assert!(hits.is_empty());
    assert_eq!(dynamic, 2);
}

#[test]
fn test_go_ruby_php_java_patterns() {
    assert_eq!(
        keys_of(
            "x := os.Getenv(\"GO_KEY\")\ny, ok := os.LookupEnv(\"GO_LOOKUP\")\n",
            "go"
        ),
        vec!["GO_KEY", "GO_LOOKUP"]
    );
    assert_eq!(
        keys_of("a = ENV[\"RB_KEY\"]\nb = ENV.fetch(\"RB_FETCH\")\n", "rb"),
        vec!["RB_FETCH", "RB_KEY"]
    );
    assert_eq!(
        keys_of(
            "<?php\n$a = getenv(\"PHP_KEY\");\n$b = $_ENV[\"PHP_ENV\"];\n",
            "php"
        ),
        vec!["PHP_ENV", "PHP_KEY"]
    );
    assert_eq!(
        keys_of("String a = System.getenv(\"JAVA_KEY\");\n", "jvm"),
        vec!["JAVA_KEY"]
    );
    // method call `->getenv(` is not a reference (look-behind excludes '>')
    assert!(keys_of("$c = $obj->getenv(\"PHP_METHOD\");\n", "php").is_empty());
}

#[test]
fn test_shell_patterns_skip_builtins_and_assigned_vars() {
    let code = "#!/usr/bin/env bash\n\
set -euo pipefail\n\
BIN=\"${APP_BIN:-python3}\"\n\
export LOCAL_SETTING=1\n\
echo \"home is $HOME and path ${PATH}\"\n\
echo \"${APP_NAME} ${APP_MODE:-dev} ${LOCAL_SETTING} ${BIN}\"\n\
# echo \"${COMMENTED_SHELL}\"\n";
    assert_eq!(keys_of(code, "sh"), vec!["APP_BIN", "APP_MODE", "APP_NAME"]);
}

#[test]
fn test_strip_comments_keeps_offsets() {
    let text = "a = 1  # note\nb = 2\n";
    let cleaned_py = strip_comments(text, "py");
    assert_eq!(cleaned_py.chars().count(), text.chars().count());
    assert_eq!(cleaned_py.matches('\n').count(), text.matches('\n').count());
    assert!(!cleaned_py.contains("note"));

    let js = "x = 1; // trailing\n/* block\ncomment */\ny = 2;\n";
    let cleaned_js = strip_comments(js, "js");
    assert_eq!(cleaned_js.chars().count(), js.chars().count());
    assert_eq!(cleaned_js.matches('\n').count(), js.matches('\n').count());
    assert!(!cleaned_js.contains("trailing"));
    assert!(!cleaned_js.contains("block"));
    assert!(cleaned_js.contains("y = 2;"));
}

#[test]
fn test_strip_comments_handles_hash_after_second_comment_marker() {
    // `a#b # c`: the first `#` is not preceded by whitespace, the second one starts a comment.
    let cleaned = strip_comments("a#b # c\n", "py");
    assert_eq!(cleaned, "a#b    \n");
}

#[test]
fn test_line_numbers_are_reported() {
    let code = "import os\n\nx = 1\ny = os.getenv('LINE_FOUR')\n";
    let (hits, _) = scan_text(code, "app.py", "py");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].key, "LINE_FOUR");
    assert_eq!(hits[0].line, 4);
    assert_eq!(hits[0].file, "app.py");
}

#[test]
fn test_check_refs_directory_scan() {
    let dir = TempDir::new("refs_dir");
    let root = dir.path();
    write_file(
        root,
        "src/app.py",
        "import os\nos.getenv(\"APP_NAME\")\nos.getenv(\"MISSING_ONE\")\n",
    );
    write_file(root, "src/web.ts", "const a = process.env.MISSING_JS;\n");
    write_file(root, "node_modules/lib.js", "process.env.IGNORED_VENDOR;\n");
    write_file(root, ".hidden/x.py", "os.getenv(\"IGNORED_HIDDEN\")\n");
    write_file(root, "notes.txt", "os.getenv('IGNORED_TXT')\n");
    write_file(root, ".env.example", ENV_TEXT);
    let root_str = root.to_str().unwrap();
    let env_path = format!("{root_str}/.env.example");
    let report = check_refs(root_str, &env_path).unwrap();
    assert_eq!(report.files_scanned, 2);
    assert_eq!(report.missing, vec!["MISSING_JS", "MISSING_ONE"]);
    assert_eq!(
        report.unused,
        vec![
            "DATABASE_URL",
            "DEBUG",
            "JWT_SECRET",
            "PORT",
            "SMTP_PASSWORD",
            "UNUSED_KEY"
        ]
    );
    assert!(!report.passed());
    assert_eq!(
        report.references_of("MISSING_ONE"),
        &[(format!("{root_str}/src/app.py"), 3)]
    );
}

#[test]
fn test_check_refs_single_file_path() {
    let dir = TempDir::new("refs_single");
    let root = dir.path();
    let app = write_file(root, "app.py", "import os\nos.getenv(\"APP_NAME\")\n");
    write_file(root, ".env.example", ENV_TEXT);
    let report = check_refs(
        app.to_str().unwrap(),
        root.join(".env.example").to_str().unwrap(),
    )
    .unwrap();
    assert_eq!(report.files_scanned, 1);
    assert!(report.missing.is_empty());
    assert!(report.passed());
}

#[test]
fn test_check_refs_missing_path_and_env_raise() {
    let dir = TempDir::new("refs_missing");
    let root = dir.path();
    let err = check_refs(root.join("nope").to_str().unwrap(), ".env.example").unwrap_err();
    assert!(err.to_string().contains("path not found"));
    write_file(root, "app.py", "x = 1\n");
    let err = check_refs(
        root.join("app.py").to_str().unwrap(),
        root.join("missing.env").to_str().unwrap(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("env file not found"));
}

#[test]
fn test_collect_files_skips_vendor_dirs() {
    let dir = TempDir::new("refs_collect");
    let root = dir.path();
    write_file(root, "keep.py", "");
    write_file(root, "skip.txt", "");
    for skipped in [
        ".git",
        "node_modules",
        ".venv",
        "dist",
        "build",
        "__pycache__",
    ] {
        write_file(root, &format!("{skipped}/inner.py"), "");
    }
    let files = collect_files(root.to_str().unwrap());
    let names: Vec<String> = files
        .iter()
        .map(|p| p.rsplit('/').next().unwrap().to_string())
        .collect();
    assert_eq!(names, vec!["keep.py"]);
}

#[test]
fn test_render_refs_text_markdown_json_never_print_env_values() {
    let dir = TempDir::new("refs_render");
    let root = dir.path();
    write_file(
        root,
        "app.py",
        "import os\nos.getenv(\"APP_NAME\")\nos.getenv(\"MISSING_KEY\")\n",
    );
    write_file(root, ".env.example", ENV_TEXT);
    let root_str = root.to_str().unwrap();
    let report = check_refs(root_str, &format!("{root_str}/.env.example")).unwrap();

    for fmt in ["text", "markdown", "json"] {
        let rendered = render_refs(&report, fmt);
        assert!(!rendered.contains("YOUR_APP_NAME"), "{fmt}");
        assert!(!rendered.contains("YOUR_SMTP_PASSWORD"), "{fmt}");
        assert!(!rendered.contains("postgres://user:password"), "{fmt}");
        assert!(rendered.contains("MISSING_KEY"), "{fmt}");
    }
    let data = json::parse(&render_refs(&report, "json")).unwrap();
    assert_eq!(data.get("mode").unwrap().as_str(), Some("check-refs"));
    assert_eq!(data.get("passed").unwrap(), &json::JsonValue::Bool(false));
    assert_eq!(data.get("unique_keys").unwrap(), &json::JsonValue::Int(2));
    let missing = data.get("missing").unwrap().as_array().unwrap();
    assert_eq!(missing[0].get("key").unwrap().as_str(), Some("MISSING_KEY"));
    assert_eq!(
        missing[0].get("suggestion").unwrap().as_str(),
        Some("MISSING_KEY=YOUR_MISSING_KEY")
    );
    let md = render_refs(&report, "markdown");
    assert!(md.contains("| Key | Where | Suggested placeholder |"));
    assert!(md.contains("`MISSING_KEY=YOUR_MISSING_KEY`"));
    let text = render_refs(&report, "text");
    assert!(text.contains("Result: FAIL"));
    assert!(text.contains("MISSING"));
    assert_eq!(
        render_refs(&report, "unknown"),
        render_refs(&report, "text")
    );
}

#[test]
fn test_large_files_are_skipped_and_symlinked_dirs_not_followed() {
    let dir = TempDir::new("refs_large");
    let root = dir.path();
    write_file(root, "big.py", &("x".repeat(2 * 1024 * 1024 + 5)));
    write_file(root, "ok.py", "os.getenv(\"OK_KEY\")\n");
    write_file(root, "target/sub.py", "os.getenv(\"LINKED_SUB_KEY\")\n");
    std::os::unix::fs::symlink(root.join("target"), root.join("linkdir")).unwrap();
    write_file(root, ".env.example", "OK_KEY=1\n");
    let root_str = root.to_str().unwrap();
    let report = check_refs(root_str, &format!("{root_str}/.env.example")).unwrap();
    assert_eq!(report.skipped_large, 1);
    assert_eq!(report.files_scanned, 1);
    assert!(report.missing.is_empty());
}
