"""Dependency-free .env parser.

Supports ``KEY=VALUE``, an optional ``export`` prefix, ``#`` full-line comments and
inline comments (whitespace before ``#``), single and double quoted values (including
multi-line quoted values), and double-quote escapes (``\\n``, ``\\r``, ``\\t``,
``\\"``, ``\\\\``, ``\\$``).

Error messages deliberately name the key and line only — never the value.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field

from .errors import EnvParseError

ASSIGN_RE = re.compile(r"^(?:export\s+)?([A-Za-z_][A-Za-z0-9_.\-]*)\s*=\s*(.*)$")


@dataclass(frozen=True)
class EnvEntry:
    key: str
    value: str
    line: int
    quote: str | None = None
    comment: str | None = None


@dataclass
class ParsedEnv:
    entries: list[EnvEntry] = field(default_factory=list)
    duplicates: list[tuple[str, int, int]] = field(default_factory=list)

    @property
    def keys(self) -> list[str]:
        seen: dict[str, None] = {}
        for entry in self.entries:
            seen.setdefault(entry.key, None)
        return list(seen)

    def mapping(self) -> dict[str, EnvEntry]:
        """Last definition wins, matching dotenv loaders."""
        out: dict[str, EnvEntry] = {}
        for entry in self.entries:
            out[entry.key] = entry
        return out


def _decode_double_escapes(raw: str) -> str:
    out: list[str] = []
    i = 0
    n = len(raw)
    while i < n:
        ch = raw[i]
        if ch == "\\" and i + 1 < n:
            nxt = raw[i + 1]
            if nxt == "n":
                out.append("\n")
            elif nxt == "r":
                out.append("\r")
            elif nxt == "t":
                out.append("\t")
            elif nxt == '"':
                out.append('"')
            elif nxt == "\\":
                out.append("\\")
            elif nxt == "$":
                out.append("$")
            else:
                out.append("\\")
                out.append(nxt)
            i += 2
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def _find_closing_quote(text: str, quote: str) -> int:
    if quote == "'":
        return text.find("'")
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch == "\\":
            i += 2
            continue
        if ch == '"':
            return i
        i += 1
    return -1


def _split_inline_comment(text: str) -> tuple[str, str | None]:
    for idx, ch in enumerate(text):
        if ch == "#" and idx > 0 and text[idx - 1].isspace():
            return text[:idx], text[idx + 1 :]
    return text, None


def parse_env(text: str) -> ParsedEnv:
    """Parse an .env document into entries. Raises EnvParseError without leaking values."""
    parsed = ParsedEnv()
    first_line: dict[str, int] = {}
    errors: list[str] = []
    lines = text.splitlines()
    i = 0
    n = len(lines)

    def add(entry: EnvEntry) -> None:
        if entry.key in first_line:
            parsed.duplicates.append((entry.key, first_line[entry.key], entry.line))
        else:
            first_line[entry.key] = entry.line
        parsed.entries.append(entry)

    while i < n:
        lineno = i + 1
        stripped = lines[i].strip()
        i += 1
        if not stripped or stripped.startswith("#"):
            continue
        match = ASSIGN_RE.match(stripped)
        if not match:
            errors.append(f"line {lineno}: expected KEY=VALUE")
            continue
        key = match.group(1)
        raw_rest = match.group(2)
        rest = raw_rest.strip()
        comment: str | None = None

        if rest.startswith('"') or rest.startswith("'"):
            quote = rest[0]
            body = rest[1:]
            value: str | None = None
            while True:
                closing = _find_closing_quote(body, quote)
                if closing >= 0:
                    after = body[closing + 1 :].strip()
                    inner = body[:closing]
                    value = _decode_double_escapes(inner) if quote == '"' else inner
                    if after:
                        if after.startswith("#"):
                            comment = after[1:].strip() or None
                        else:
                            errors.append(
                                f"line {lineno}: unexpected text after the closing quote of {key}"
                            )
                    break
                if i >= n:
                    errors.append(f"line {lineno}: unterminated {quote}-quoted value for {key}")
                    break
                body = body + "\n" + lines[i]
                i += 1
            if value is not None:
                add(EnvEntry(key, value, lineno, quote, comment))
        else:
            value_part, comment_part = _split_inline_comment(raw_rest)
            value = value_part.strip()
            if comment_part is not None:
                comment = comment_part.strip() or None
            add(EnvEntry(key, value, lineno, None, comment))

    if errors:
        raise EnvParseError("; ".join(errors))
    return parsed
