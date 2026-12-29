"""Scan source code for environment-variable references and compare with an env file.

Recognised patterns:
* Python: ``os.getenv("K")``, ``getenv("K")``, ``os.environ.get/setdefault/pop("K")``, ``os.environ["K"]``,
  ``environ.get("K")``, ``environ["K"]``;
* JavaScript / TypeScript: ``process.env.K``, ``process.env["K"]``, ``import.meta.env.K``,
  ``Deno.env.get("K")``, ``const { A, B } = process.env``;
* Go: ``os.Getenv("K")``, ``os.LookupEnv("K")``;
* Ruby: ``ENV["K"]``, ``ENV.fetch("K")``;
* PHP: ``getenv("K")``, ``$_ENV["K"]``;
* Java / Kotlin: ``System.getenv("K")``;
* Shell: ``${UPPER_KEY}`` / ``$UPPER_KEY`` (standard shell built-ins ignored).

Reports key names and source locations only — never env values.
"""

from __future__ import annotations

import json
import os
import re
from dataclasses import dataclass, field
from pathlib import Path

from . import __version__
from .errors import EnvSyncError
from .parser import parse_env

MAX_FILE_BYTES = 2 * 1024 * 1024

SKIP_DIRS = {
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    ".venv",
    "venv",
    "env",
    "dist",
    "build",
    "__pycache__",
    ".pytest_cache",
    ".ruff_cache",
    ".mypy_cache",
    ".tox",
    ".nox",
    ".eggs",
    ".next",
    ".nuxt",
    "coverage",
    "htmlcov",
    "vendor",
    "target",
}

LANG_BY_SUFFIX = {
    ".py": "py",
    ".pyw": "py",
    ".js": "js",
    ".jsx": "js",
    ".mjs": "js",
    ".cjs": "js",
    ".ts": "js",
    ".tsx": "js",
    ".vue": "js",
    ".svelte": "js",
    ".go": "go",
    ".rb": "rb",
    ".php": "php",
    ".java": "jvm",
    ".kt": "jvm",
    ".kts": "jvm",
    ".sh": "sh",
    ".bash": "sh",
    ".zsh": "sh",
}

SHELL_BUILTINS = {
    "PATH",
    "HOME",
    "PWD",
    "OLDPWD",
    "USER",
    "LOGNAME",
    "SHELL",
    "IFS",
    "TERM",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TMPDIR",
    "HOSTNAME",
    "UID",
    "EUID",
    "PPID",
    "RANDOM",
    "SECONDS",
    "LINENO",
    "BASH_SOURCE",
    "FUNCNAME",
    "BASH_REMATCH",
    "PS1",
    "PS2",
    "PS3",
    "PS4",
    "EDITOR",
    "VISUAL",
    "PAGER",
    "TZ",
    "OSTYPE",
    "BASH_VERSION",
    "SHLVL",
    "_",
}

_KP = r"(?P<key>[A-Za-z_][A-Za-z0-9_.]*)"
_KJ = r"(?P<key>[A-Za-z_][A-Za-z0-9_]*)"

# Shell scripts assign plenty of local variables; those are not "env keys missing from .env.example".
SH_ASSIGN_RE = re.compile(
    r"(?:^|[;\s])(?:export\s+|local\s+|readonly\s+|declare(?:\s+-\w+)*\s+)?([A-Z_][A-Z0-9_]*)="
)

LANG_PATTERNS: dict[str, list[re.Pattern[str]]] = {
    "py": [
        re.compile(r"os\.getenv\(\s*[\"']" + _KP + r"[\"']"),
        re.compile(r"(?<![\w.])getenv\(\s*[\"']" + _KP + r"[\"']"),
        re.compile(r"os\.environ(?:\.get|\.setdefault|\.pop)\(\s*[\"']" + _KP + r"[\"']"),
        re.compile(r"os\.environ\[\s*[\"']" + _KP + r"[\"']\s*\]"),
        re.compile(r"(?<![\w.])environ(?:\.get|\.setdefault|\.pop)\(\s*[\"']" + _KP + r"[\"']"),
        re.compile(r"(?<![\w.])environ\[\s*[\"']" + _KP + r"[\"']\s*\]"),
    ],
    "js": [
        re.compile(r"\bprocess\.env\." + _KJ),
        re.compile(r"\bprocess\.env\[\s*[\"']" + _KJ + r"[\"']\s*\]"),
        re.compile(r"\bimport\.meta\.env\." + _KJ),
        re.compile(r"\bimport\.meta\.env\[\s*[\"']" + _KJ + r"[\"']\s*\]"),
        re.compile(r"\bDeno\.env\.get\(\s*[\"']" + _KJ + r"[\"']"),
    ],
    "go": [
        re.compile(r"\bos\.(?:Getenv|LookupEnv)\(\s*\"" + _KJ + r"\""),
    ],
    "rb": [
        re.compile(r"\bENV\[\s*[\"']" + _KJ + r"[\"']\s*\]"),
        re.compile(r"\bENV\.fetch\(\s*[\"']" + _KJ + r"[\"']"),
    ],
    "php": [
        re.compile(r"(?<![\w.>])getenv\(\s*[\"']" + _KJ + r"[\"']"),
        re.compile(r"\$_ENV\[\s*[\"']" + _KJ + r"[\"']\s*\]"),
    ],
    "jvm": [
        re.compile(r"\bSystem\.getenv\(\s*\"" + _KJ + r"\""),
    ],
    "sh": [
        re.compile(r"\$\{(?P<key>[A-Z_][A-Z0-9_]*)(?:[:?\-+=][^}]*)?\}"),
        re.compile(r"\$(?P<key>[A-Z_][A-Z0-9_]{2,})\b"),
    ],
}

DESTRUCTURE_RE = re.compile(r"\b(?:const|let|var)\s*\{([^}]*)\}\s*=\s*process\.env\b")
IDENT_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")

DYNAMIC_PATTERNS: dict[str, list[re.Pattern[str]]] = {
    "py": [
        re.compile(r"os\.(?:getenv|environ\.get)\(\s*(?:f[\"']|[A-Za-z_])"),
        re.compile(r"os\.environ\[\s*[A-Za-z_]"),
    ],
    "js": [
        re.compile(r"process\.env\[\s*(?:[A-Za-z_$]|`)"),
    ],
}


@dataclass
class RefHit:
    key: str
    file: str
    line: int
    lang: str


@dataclass
class RefReport:
    path: str
    env_file: str
    env_keys: list[str] = field(default_factory=list)
    files_scanned: int = 0
    refs_found: int = 0
    dynamic_refs: int = 0
    skipped_large: int = 0
    missing: list[str] = field(default_factory=list)
    unused: list[str] = field(default_factory=list)
    references: dict[str, list[tuple[str, int]]] = field(default_factory=dict)

    @property
    def passed(self) -> bool:
        return not self.missing

    def to_dict(self) -> dict:
        return {
            "tool": "env-example-sync",
            "version": __version__,
            "mode": "check-refs",
            "path": self.path,
            "env_file": self.env_file,
            "env_keys": len(self.env_keys),
            "files_scanned": self.files_scanned,
            "refs_found": self.refs_found,
            "unique_keys": len(self.references),
            "dynamic_refs": self.dynamic_refs,
            "skipped_large_files": self.skipped_large,
            "missing": [
                {
                    "key": key,
                    "references": [{"file": f, "line": line} for f, line in self.references[key]],
                    "suggestion": f"{key}=YOUR_{key}",
                }
                for key in self.missing
            ],
            "unused": self.unused,
            "passed": self.passed,
        }


def _blank(match: re.Match[str]) -> str:
    return "".join(ch if ch == "\n" else " " for ch in match.group(0))


def strip_comments(text: str, lang: str) -> str:
    """Blank out comments while keeping character offsets (and newlines) intact."""
    if lang in ("js", "go", "jvm", "php"):
        text = re.sub(r"/\*.*?\*/", _blank, text, flags=re.S)
        text = re.sub(r"//[^\n]*", _blank, text)
    if lang in ("py", "sh", "rb", "php"):
        text = re.sub(r"(?m)^[ \t]*#[^\n]*", _blank, text)
        text = re.sub(r"(?<=\s)#[^\n]*", _blank, text)
    return text


def lang_for(path: Path) -> str | None:
    return LANG_BY_SUFFIX.get(path.suffix.lower())


def collect_files(root: Path) -> list[Path]:
    if root.is_file():
        return [root]
    found: list[Path] = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(
            d for d in dirnames if d not in SKIP_DIRS and not d.startswith(".")
        )
        for name in sorted(filenames):
            candidate = Path(dirpath) / name
            if lang_for(candidate) is not None:
                found.append(candidate)
    return found


def _line_of(text: str, pos: int) -> int:
    return text.count("\n", 0, pos) + 1


def _destructured_keys(text: str, lang: str) -> list[tuple[str, int]]:
    hits: list[tuple[str, int]] = []
    if lang != "js":
        return hits
    for match in DESTRUCTURE_RE.finditer(text):
        line = _line_of(text, match.start())
        for raw_item in match.group(1).split(","):
            item = raw_item.strip()
            if not item or item.startswith("..."):
                continue
            item = item.split("=", 1)[0].strip()
            if ":" in item:
                key_part = item.split(":", 1)[0].strip()
            else:
                key_part = item.strip()
            if IDENT_RE.match(key_part):
                hits.append((key_part, line))
    return hits


def scan_text(text: str, file_label: str, lang: str) -> tuple[list[RefHit], int]:
    cleaned = strip_comments(text, lang)
    sh_assigned: set[str] = set()
    if lang == "sh":
        sh_assigned = set(SH_ASSIGN_RE.findall(cleaned))
    hits: list[RefHit] = []
    for pattern in LANG_PATTERNS[lang]:
        for match in pattern.finditer(cleaned):
            key = match.group("key")
            if lang == "sh" and (key in SHELL_BUILTINS or key in sh_assigned):
                continue
            hits.append(RefHit(key, file_label, _line_of(cleaned, match.start()), lang))
    for key, line in _destructured_keys(cleaned, lang):
        hits.append(RefHit(key, file_label, line, lang))
    dynamic = 0
    for pattern in DYNAMIC_PATTERNS.get(lang, []):
        dynamic += sum(1 for _ in pattern.finditer(cleaned))
    return hits, dynamic


def check_refs(root: Path, env_path: Path) -> RefReport:
    if not root.exists():
        raise EnvSyncError(f"path not found: {root}")
    if not env_path.is_file():
        raise EnvSyncError(f"env file not found: {env_path}")

    try:
        env_text = env_path.read_text(encoding="utf-8")
    except UnicodeDecodeError as exc:
        raise EnvSyncError(f"{env_path}: not valid UTF-8 text") from exc
    env_parsed = parse_env(env_text)
    env_keys = env_parsed.keys

    report = RefReport(path=str(root), env_file=str(env_path), env_keys=env_keys)
    files = collect_files(root)
    all_hits: list[RefHit] = []
    for path in files:
        lang = lang_for(path)
        if lang is None:
            lang = "py" if path.suffix == ".py" else None
        if lang is None:
            continue
        try:
            size = path.stat().st_size
        except OSError:
            continue
        if size > MAX_FILE_BYTES:
            report.skipped_large += 1
            continue
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        report.files_scanned += 1
        hits, dynamic = scan_text(text, str(path), lang)
        report.refs_found += len(hits)
        report.dynamic_refs += dynamic
        all_hits.extend(hits)

    env_set = set(env_keys)
    for hit in all_hits:
        refs = report.references.setdefault(hit.key, [])
        loc = (hit.file, hit.line)
        if loc not in refs:
            refs.append(loc)
    for key in report.references:
        report.references[key].sort()
    report.missing = sorted(k for k in report.references if k not in env_set)
    report.unused = sorted(k for k in env_keys if k not in report.references)
    return report


def render_refs_text(report: RefReport) -> str:
    lines = [
        f"env-example-sync check-refs {__version__}",
        f"  path : {report.path}",
        f"  env  : {report.env_file} ({len(report.env_keys)} keys)",
        "",
        f"Scanned {report.files_scanned} file(s): {report.refs_found} env reference(s), "
        f"{len(report.references)} unique key(s), {report.dynamic_refs} dynamic reference(s).",
    ]
    if report.missing:
        lines.append("")
        width = max(len("MISSING"), max(len(k) for k in report.missing))
        for key in report.missing:
            locations = ", ".join(f"{f}:{line}" for f, line in report.references[key])
            lines.append(f"{'MISSING':<{width}}  {key:<{width}}  {locations}")
    if report.unused:
        lines.append("")
        lines.append("Unused in code (info): " + ", ".join(report.unused))
    lines.append("")
    if report.missing:
        lines.append(
            f"Result: FAIL — {len(report.missing)} key(s) referenced in code are missing from "
            f"{report.env_file}."
        )
    else:
        lines.append(f"Result: OK — every key referenced in code exists in {report.env_file}.")
    return "\n".join(lines) + "\n"


def _md_cell(text: str) -> str:
    return str(text).replace("|", "\\|").replace("\n", " ")


def render_refs_markdown(report: RefReport) -> str:
    lines = [
        "## env-example-sync check-refs",
        "",
        f"- **path**: `{report.path}`",
        f"- **env**: `{report.env_file}` ({len(report.env_keys)} keys)",
        f"- **result**: {'FAIL' if report.missing else 'OK'} — {len(report.missing)} missing, "
        f"{report.refs_found} reference(s) in {report.files_scanned} file(s), "
        f"{report.dynamic_refs} dynamic",
    ]
    if report.missing:
        lines += [
            "",
            "| Key | Where | Suggested placeholder |",
            "| --- | --- | --- |",
        ]
        for key in report.missing:
            where = ", ".join(f"`{_md_cell(f)}:{line}`" for f, line in report.references[key])
            lines.append(f"| `{_md_cell(key)}` | {where} | `{key}=YOUR_{key}` |")
    if report.unused:
        lines.append("")
        lines.append("Unused in code (info): " + ", ".join(f"`{k}`" for k in report.unused))
    return "\n".join(lines) + "\n"


def render_refs(report: RefReport, fmt: str = "text") -> str:
    if fmt == "json":
        return json.dumps(report.to_dict(), ensure_ascii=False, indent=2) + "\n"
    if fmt == "markdown":
        return render_refs_markdown(report)
    return render_refs_text(report)
