"""Build a safe .env.example from .env + the existing .env.example.

Rules:
* keys present in .env but missing from .env.example are appended with a placeholder;
* example values that are already placeholders (or empty) are kept untouched;
* example values that equal the real .env value and look like a secret, or that
  look like a secret on their own, are replaced with a placeholder;
* comments and ordering of .env.example are preserved (``--no-keep-comments`` drops comments);
* keys only in .env.example are kept unless ``--prune`` is set;
* the .env value itself is never copied into the generated text.
"""

from __future__ import annotations

from dataclasses import dataclass, field

from .infer import is_placeholder, looks_secret, make_placeholder
from .parser import ASSIGN_RE, ParsedEnv, parse_env


@dataclass
class SyncResult:
    new_text: str = ""
    added: list[str] = field(default_factory=list)
    replaced: list[str] = field(default_factory=list)
    removed: list[str] = field(default_factory=list)
    kept: int = 0
    unchanged: bool = False


def build_synced_example(
    example_text: str,
    env: ParsedEnv,
    *,
    placeholder: str = "auto",
    keep_comments: bool = True,
    prune: bool = False,
) -> SyncResult:
    example = parse_env(example_text)
    env_map = env.mapping()
    ex_map = example.mapping()
    result = SyncResult()

    lines = example_text.splitlines()
    out_lines: list[str] = []
    present_keys: set[str] = set()

    for raw in lines:
        stripped = raw.strip()
        if not stripped:
            out_lines.append(raw)
            continue
        if stripped.startswith("#"):
            if keep_comments:
                out_lines.append(raw)
            continue
        match = ASSIGN_RE.match(stripped)
        if not match:
            out_lines.append(raw)
            continue
        key = match.group(1)
        if key in present_keys:
            out_lines.append(raw)
            continue
        present_keys.add(key)

        if key not in env_map:
            if prune:
                result.removed.append(key)
                continue
            out_lines.append(raw)
            result.kept += 1
            continue

        env_entry = env_map[key]
        example_value = ex_map[key].value
        if example_value == "" or is_placeholder(example_value):
            out_lines.append(raw)
            result.kept += 1
            continue
        if example_value == env_entry.value and looks_secret(key, env_entry.value):
            out_lines.append(f"{key}={make_placeholder(key, env_entry.value, placeholder)}")
            result.replaced.append(key)
            continue
        if looks_secret(key, example_value):
            out_lines.append(f"{key}={make_placeholder(key, env_entry.value, placeholder)}")
            result.replaced.append(key)
            continue
        out_lines.append(raw)
        result.kept += 1

    for key, entry in env_map.items():
        if key in present_keys:
            continue
        out_lines.append(f"{key}={make_placeholder(key, entry.value, placeholder)}")
        result.added.append(key)
        present_keys.add(key)

    text = "\n".join(out_lines)
    text = text.rstrip("\n") + "\n" if text.strip() else ""
    result.new_text = text
    result.unchanged = text == example_text
    return result


def render_sync_summary(result: SyncResult, *, applied: bool, target: str) -> str:
    parts: list[str] = []
    if result.added:
        parts.append(f"{len(result.added)} key(s) added: {', '.join(result.added)}")
    if result.replaced:
        parts.append(
            f"{len(result.replaced)} value(s) replaced with placeholders: {', '.join(result.replaced)}"
        )
    if result.removed:
        parts.append(f"{len(result.removed)} key(s) pruned: {', '.join(result.removed)}")
    if not parts:
        parts.append("no changes")
    body = "; ".join(parts)
    if applied:
        return f"env-example-sync: wrote {target} — {body}"
    return (
        f"env-example-sync: dry-run — {body} ({target}). Nothing written; "
        "re-run with --write to apply or --output FILE to save the preview."
    )
