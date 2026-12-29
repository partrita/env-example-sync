"""Compare .env with .env.example. Findings carry key names and value *types* only."""

from __future__ import annotations

import json
from dataclasses import dataclass, field

from . import __version__
from .infer import infer_value_type, is_placeholder, looks_secret
from .parser import ParsedEnv

SEVERITY_RANK = {"drift": 0, "warn": 1, "info": 2}

STATUS_HELP = {
    "missing_in_example": ("drift", "present in .env but absent from .env.example"),
    "same_value": ("drift", "example holds the same secret-looking value as .env"),
    "example_looks_like_secret": ("warn", "example value looks like a real secret"),
    "duplicate_in_env": ("warn", "defined more than once in .env; last value wins"),
    "duplicate_in_example": ("warn", "defined more than once in .env.example"),
    "extra_in_example": ("info", "documented in .env.example but not set in .env"),
}


@dataclass(frozen=True)
class Finding:
    key: str
    status: str
    severity: str
    value_type: str
    detail: str


@dataclass
class DiffReport:
    env_file: str
    example_file: str
    counts: dict[str, int] = field(default_factory=dict)
    findings: list[Finding] = field(default_factory=list)

    @property
    def drift(self) -> bool:
        return bool(self.counts.get("drift", 0))

    @property
    def passed(self) -> bool:
        return not self.drift

    def to_dict(self) -> dict:
        return {
            "tool": "env-example-sync",
            "version": __version__,
            "mode": "diff",
            "env_file": self.env_file,
            "example_file": self.example_file,
            "counts": self.counts,
            "drift": self.drift,
            "passed": self.passed,
            "findings": [
                {
                    "key": f.key,
                    "status": f.status,
                    "severity": f.severity,
                    "value_type": f.value_type,
                    "detail": f.detail,
                }
                for f in self.findings
            ],
        }


def diff_env(env: ParsedEnv, example: ParsedEnv, env_file: str, example_file: str) -> DiffReport:
    env_map = env.mapping()
    ex_map = example.mapping()
    findings: list[Finding] = []
    in_sync = 0

    for key, entry in env_map.items():
        env_value = entry.value
        if key not in ex_map:
            severity, detail = STATUS_HELP["missing_in_example"]
            findings.append(
                Finding(key, "missing_in_example", severity, infer_value_type(key, env_value), detail)
            )
            continue
        example_value = ex_map[key].value
        if env_value and example_value == env_value and looks_secret(key, env_value):
            severity, detail = STATUS_HELP["same_value"]
            findings.append(Finding(key, "same_value", severity, infer_value_type(key, env_value), detail))
            continue
        if example_value and looks_secret(key, example_value) and not is_placeholder(example_value):
            severity, detail = STATUS_HELP["example_looks_like_secret"]
            findings.append(
                Finding(
                    key,
                    "example_looks_like_secret",
                    severity,
                    infer_value_type(key, example_value),
                    detail,
                )
            )
            continue
        in_sync += 1

    for key, entry in ex_map.items():
        if key not in env_map:
            severity, detail = STATUS_HELP["extra_in_example"]
            findings.append(
                Finding(key, "extra_in_example", severity, infer_value_type(key, entry.value), detail)
            )

    seen_duplicates: set[str] = set()
    for key, first, dup in env.duplicates:
        if key in seen_duplicates:
            continue
        seen_duplicates.add(key)
        severity, _ = STATUS_HELP["duplicate_in_env"]
        findings.append(
            Finding(
                key,
                "duplicate_in_env",
                severity,
                infer_value_type(key, env_map[key].value),
                f"defined more than once in .env (lines {first} and {dup}); last value wins",
            )
        )
    seen_dup_example: set[str] = set()
    for key, first, dup in example.duplicates:
        if key in seen_dup_example:
            continue
        seen_dup_example.add(key)
        severity, _ = STATUS_HELP["duplicate_in_example"]
        findings.append(
            Finding(
                key,
                "duplicate_in_example",
                severity,
                infer_value_type(key, ex_map[key].value),
                f"defined more than once in .env.example (lines {first} and {dup})",
            )
        )

    findings.sort(key=lambda f: (SEVERITY_RANK[f.severity], f.status, f.key))

    def count(status: str) -> int:
        return sum(1 for f in findings if f.status == status)

    counts = {
        "env_keys": len(env_map),
        "example_keys": len(ex_map),
        "in_sync": in_sync,
        "missing_in_example": count("missing_in_example"),
        "extra_in_example": count("extra_in_example"),
        "same_value": count("same_value"),
        "example_looks_like_secret": count("example_looks_like_secret"),
        "duplicate_in_env": count("duplicate_in_env"),
        "duplicate_in_example": count("duplicate_in_example"),
    }
    counts["drift"] = counts["missing_in_example"] + counts["same_value"]
    counts["warnings"] = (
        counts["example_looks_like_secret"]
        + counts["duplicate_in_env"]
        + counts["duplicate_in_example"]
    )
    counts["info"] = counts["extra_in_example"]
    return DiffReport(env_file=env_file, example_file=example_file, counts=counts, findings=findings)


def render_diff_text(report: DiffReport) -> str:
    counts = report.counts
    lines = [
        f"env-example-sync diff {__version__}",
        f"  env     : {report.env_file} ({counts['env_keys']} keys)",
        f"  example : {report.example_file} ({counts['example_keys']} keys)",
        "",
        "Summary",
        f"  in sync                   : {counts['in_sync']}",
        f"  missing in .env.example   : {counts['missing_in_example']}  (drift)",
        f"  same secret-looking value : {counts['same_value']}  (drift)",
        f"  example looks like secret : {counts['example_looks_like_secret']}  (warn)",
        f"  duplicate keys            : {counts['duplicate_in_env'] + counts['duplicate_in_example']}  (warn)",
        f"  extra in .env.example     : {counts['extra_in_example']}  (info)",
    ]
    if report.findings:
        lines.append("")
        width_status = max(len("status"), max(len(f.status) for f in report.findings))
        width_key = max(len("key"), max(len(f.key) for f in report.findings))
        width_type = max(len("type"), max(len(f.value_type) for f in report.findings))
        lines.append(f"{'SEVERITY':<7}  {'STATUS':<{width_status}}  {'KEY':<{width_key}}  {'TYPE':<{width_type}}  DETAIL")
        for f in report.findings:
            lines.append(
                f"{f.severity.upper():<7}  {f.status:<{width_status}}  {f.key:<{width_key}}  "
                f"{f.value_type:<{width_type}}  {f.detail}"
            )
    lines.append("")
    if report.drift:
        lines.append(
            f"Result: DRIFT — {counts['drift']} drift finding(s), {counts['warnings']} warning(s), "
            f"{counts['info']} info. Run `env-example-sync sync` to preview a fix for "
            f"{report.example_file}."
        )
    else:
        lines.append(
            f"Result: OK — no drift between {report.env_file} and {report.example_file} "
            f"({counts['warnings']} warning(s), {counts['info']} info)."
        )
    return "\n".join(lines) + "\n"


def _md_cell(text: str) -> str:
    return str(text).replace("|", "\\|").replace("\n", " ")


def render_diff_markdown(report: DiffReport) -> str:
    counts = report.counts
    lines = [
        "## env-example-sync diff",
        "",
        f"- **env**: `{report.env_file}` ({counts['env_keys']} keys)",
        f"- **example**: `{report.example_file}` ({counts['example_keys']} keys)",
        f"- **result**: {'DRIFT' if report.drift else 'OK'} — {counts['drift']} drift, "
        f"{counts['warnings']} warning(s), {counts['info']} info",
        "",
        "| Check | Count |",
        "| --- | ---: |",
        f"| in sync | {counts['in_sync']} |",
        f"| missing in .env.example (drift) | {counts['missing_in_example']} |",
        f"| same secret-looking value (drift) | {counts['same_value']} |",
        f"| example looks like secret (warn) | {counts['example_looks_like_secret']} |",
        f"| duplicate keys (warn) | {counts['duplicate_in_env'] + counts['duplicate_in_example']} |",
        f"| extra in .env.example (info) | {counts['extra_in_example']} |",
    ]
    if report.findings:
        lines += [
            "",
            "| Severity | Status | Key | Type | Detail |",
            "| --- | --- | --- | --- | --- |",
        ]
        for f in report.findings:
            lines.append(
                f"| {f.severity} | {f.status} | `{_md_cell(f.key)}` | {f.value_type} | {_md_cell(f.detail)} |"
            )
    return "\n".join(lines) + "\n"


def render_diff(report: DiffReport, fmt: str = "text") -> str:
    if fmt == "json":
        return json.dumps(report.to_dict(), ensure_ascii=False, indent=2) + "\n"
    if fmt == "markdown":
        return render_diff_markdown(report)
    return render_diff_text(report)
