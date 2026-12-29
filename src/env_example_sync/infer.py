"""Value-shape inference, placeholder detection and placeholder generation.

Nothing in this module ever emits or logs a raw value: callers only get type names
(``url``, ``port``, ``bool``, ``token``, ...) and generated placeholders.
"""

from __future__ import annotations

import re

PLACEHOLDER_MODES = ("auto", "key", "empty", "angle")

URL_RE = re.compile(r"^[A-Za-z][A-Za-z0-9+.\-]*://\S+$")
EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[A-Za-z]{2,}$")
HOST_RE = re.compile(
    r"^(?:localhost|[a-z0-9\-]+(?:\.[a-z0-9\-]+)+|(?:\d{1,3}\.){3}\d{1,3})(?::\d{1,5})?$",
    re.IGNORECASE,
)
INT_RE = re.compile(r"^[+-]?\d+$")
FLOAT_RE = re.compile(r"^[+-]?(?:\d+\.\d*|\.\d+)$")
WINDOWS_PATH_RE = re.compile(r"^[A-Za-z]:[\\/]")
TOKEN_PREFIX_RE = re.compile(
    r"^(?:sk[-_]|pk_(?:live|test)_|rk_(?:live|test)_|gh[pousr]_|github_pat_|glpat-|xox[abprs]-|xapp-|"
    r"AKIA|ASIA|AIza|ya29\.|npm_|shpat_|sq0[a-z]_|SG\.|hf_|re_|dop_v1_|Bearer\s)"
)
JWT_RE = re.compile(r"^eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$")
TOKEN_CHARS_RE = re.compile(r"^[A-Za-z0-9+/=_\-.]+$")

SECRET_PARTS = {
    "SECRET",
    "SECRETS",
    "TOKEN",
    "TOKENS",
    "PASSWORD",
    "PASSWD",
    "PASS",
    "PWD",
    "PASSCODE",
    "CREDENTIAL",
    "CREDENTIALS",
    "AUTH",
    "AUTHORIZATION",
    "APIKEY",
    "SIGNATURE",
    "SIGNING",
    "PRIVATEKEY",
    "CERT",
    "COOKIE",
    "SESSION",
    "PIN",
}
KEY_SUFFIX_PREFIXES = {
    "API",
    "ACCESS",
    "SECRET",
    "PRIVATE",
    "SIGNING",
    "ENCRYPTION",
    "MASTER",
    "LICENSE",
    "CLIENT",
    "WEBHOOK",
    "SERVICE",
    "ADMIN",
    "APP",
    "OPENAI",
    "STRIPE",
    "AWS",
    "GITHUB",
    "SMTP",
    "JWT",
    "DATABASE",
    "DB",
    "REDIS",
    "SENTRY",
    "ANALYTICS",
    "ENCRYPT",
    "HMAC",
}

PLACEHOLDER_WORDS = {
    "changeme",
    "change_me",
    "change-me",
    "placeholder",
    "todo",
    "none",
    "null",
    "example",
    "dummy",
    "sample",
    "test",
    "password",
    "secret",
    "token",
    "xxx",
    "xxxx",
    "replace_me",
    "replace-me",
    "fill_me",
    "required",
}
PLACEHOLDER_PREFIXES = (
    "your_",
    "your-",
    "your ",
    "example",
    "replace",
    "dummy",
    "sample",
    "changeme",
    "todo",
)
SAFE_HOST_FRAGMENTS = ("example.com", "example.org", "localhost", "127.0.0.1", "0.0.0.0")
BOOL_WORDS = {"true", "false", "yes", "no", "on", "off"}


def key_parts(key: str) -> list[str]:
    return [part for part in re.split(r"[^A-Za-z0-9]+", key.upper()) if part]


def is_secret_key(key: str) -> bool:
    parts = key_parts(key)
    if any(part in SECRET_PARTS for part in parts):
        return True
    return len(parts) >= 2 and parts[-1] == "KEY" and any(p in KEY_SUFFIX_PREFIXES for p in parts[:-1])


def looks_like_token_value(value: str) -> bool:
    v = value.strip()
    if not v or len(v) < 8:
        return False
    if TOKEN_PREFIX_RE.match(v) or JWT_RE.match(v):
        return True
    if re.fullmatch(r"[0-9a-fA-F]{32,}", v):
        return True
    if len(v) >= 24 and TOKEN_CHARS_RE.match(v):
        digits = sum(ch.isdigit() for ch in v)
        letters = sum(ch.isalpha() for ch in v)
        if digits and letters:
            return True
        if len(set(v)) >= 12 and len(v) >= 32:
            return True
    return False


def is_placeholder(value: str) -> bool:
    """True when a value reads as a placeholder / safe example rather than a secret."""
    v = value.strip()
    if not v:
        return True
    low = v.lower()
    if low in PLACEHOLDER_WORDS:
        return True
    if v.startswith("<") and v.endswith(">"):
        return True
    if v.startswith("${") and v.endswith("}"):
        return True
    if "{{" in v and "}}" in v:
        return True
    if low.startswith(PLACEHOLDER_PREFIXES):
        return True
    if re.fullmatch(r"[*xX.\-_]{3,}", v):
        return True
    if any(fragment in low for fragment in SAFE_HOST_FRAGMENTS):
        return True
    return False


def looks_secret(key: str, value: str) -> bool:
    """Heuristic: does this value look like a real credential that must never sit in .env.example?"""
    v = value.strip()
    if not v:
        return False
    if URL_RE.match(v) and "://" in v:
        after = v.split("://", 1)[1]
        authority = after.split("/", 1)[0]
        if "@" in authority:
            userinfo = authority.rsplit("@", 1)[0]
            if ":" in userinfo:
                password = userinfo.rsplit(":", 1)[1]
                if password and not is_placeholder(password) and password.lower() not in {
                    "pass",
                    "password",
                    "secret",
                    "pwd",
                }:
                    return True
    if is_placeholder(v):
        return False
    if looks_like_token_value(v):
        return True
    if is_secret_key(key) and len(v) >= 8:
        return True
    return False


def infer_value_type(key: str, value: str) -> str:
    v = value.strip()
    if not v:
        return "empty"
    if v.lower() in BOOL_WORDS:
        return "bool"
    if URL_RE.match(v):
        return "url"
    if EMAIL_RE.match(v):
        return "email"
    if (v.startswith("{") and v.endswith("}")) or (v.startswith("[") and v.endswith("]")):
        return "json"
    if v.startswith(("/", "./", "../", "~/")) or WINDOWS_PATH_RE.match(v):
        return "path"
    if INT_RE.match(v):
        if "PORT" in key.upper():
            try:
                if 0 <= int(v) <= 65535:
                    return "port"
            except ValueError:  # pragma: no cover - INT_RE guarantees digits
                pass
        return "int"
    if FLOAT_RE.match(v):
        return "float"
    if looks_like_token_value(v) or is_secret_key(key):
        return "token"
    if HOST_RE.match(v):
        return "host"
    return "string"


def make_placeholder(key: str, value: str = "", mode: str = "auto") -> str:
    """Return the literal text to place after ``KEY=`` in .env.example."""
    if mode == "key":
        return f"YOUR_{key}"
    if mode == "empty":
        return '""'
    if mode == "angle":
        return "<required>"
    if mode != "auto":
        raise ValueError(f"unknown placeholder mode: {mode!r}")
    vtype = infer_value_type(key, value)
    if vtype == "url":
        scheme = value.strip().split("://", 1)[0].lower()
        return "https://example.com" if scheme in ("http", "https") else f"{scheme}://example.com"
    if vtype == "port":
        return "8080"
    if vtype == "int":
        return "0"
    if vtype == "float":
        return "0.0"
    if vtype == "bool":
        return "true"
    if vtype == "email":
        return "you@example.com"
    if vtype == "json":
        return "{}"
    if vtype == "path":
        slug = re.sub(r"[^a-z0-9]+", "-", key.lower()).strip("-")
        return f"/path/to/{slug}"
    if vtype == "host":
        return "localhost"
    if vtype == "token":
        return f"YOUR_{key}"
    return f"YOUR_{key}"
