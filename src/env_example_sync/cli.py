"""Command line interface for env-example-sync."""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence
from pathlib import Path

from . import __version__
from .diffing import diff_env, render_diff
from .errors import EnvSyncError
from .infer import PLACEHOLDER_MODES
from .parser import parse_env
from .refs import check_refs, render_refs
from .syncing import build_synced_example, render_sync_summary

PROG = "env-example-sync"


def _read_text(path_str: str, label: str) -> str:
    path = Path(path_str)
    if not path.exists():
        raise EnvSyncError(f"{label} file not found: {path_str}")
    if path.is_dir():
        raise EnvSyncError(f"{label} is a directory, not a file: {path_str}")
    try:
        return path.read_text(encoding="utf-8")
    except UnicodeDecodeError as exc:
        raise EnvSyncError(f"{path_str}: not valid UTF-8 text") from exc


def _write_text(path_str: str, text: str) -> None:
    path = Path(path_str)
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    except OSError as exc:
        raise EnvSyncError(f"cannot write {path_str}: {exc.strerror or exc}") from exc


def _same_file(a: str, b: str) -> bool:
    try:
        return os.path.samefile(a, b)
    except OSError:
        return os.path.realpath(a) == os.path.realpath(b)


def _resolve_pair(files: Sequence[str], command: str) -> tuple[str, str]:
    if len(files) == 0:
        return ".env", ".env.example"
    if len(files) == 1:
        return files[0], ".env.example"
    if len(files) == 2:
        return files[0], files[1]
    raise EnvSyncError(f"{command} takes at most two files: [.env] [.env.example]")


def _cmd_diff(args: argparse.Namespace) -> int:
    env_path, ex_path = _resolve_pair(args.files, "diff")
    env_parsed = parse_env(_read_text(env_path, "env"))
    ex_parsed = parse_env(_read_text(ex_path, "example"))
    report = diff_env(env_parsed, ex_parsed, env_path, ex_path)
    text = render_diff(report, args.format)
    if args.output:
        _write_text(args.output, text)
        print(f"report written to {args.output}", file=sys.stderr)
    else:
        sys.stdout.write(text)
    if args.fail_on_drift and report.drift:
        return 1
    return 0


def _cmd_sync(args: argparse.Namespace) -> int:
    env_path, ex_path = _resolve_pair(args.files, "sync")
    if _same_file(env_path, ex_path):
        raise EnvSyncError("refusing to sync: .env and .env.example resolve to the same file")
    env_parsed = parse_env(_read_text(env_path, "env"))
    example_text = _read_text(ex_path, "example")
    result = build_synced_example(
        example_text,
        env_parsed,
        placeholder=args.placeholder,
        keep_comments=args.keep_comments,
        prune=args.prune,
    )
    if args.write:
        _write_text(ex_path, result.new_text)
        print(render_sync_summary(result, applied=True, target=ex_path), file=sys.stderr)
    elif args.output:
        if _same_file(args.output, env_path):
            raise EnvSyncError("refusing to write the generated example over the .env file")
        _write_text(args.output, result.new_text)
        print(render_sync_summary(result, applied=True, target=args.output), file=sys.stderr)
    else:
        sys.stdout.write(result.new_text)
        print(render_sync_summary(result, applied=False, target=ex_path), file=sys.stderr)
    return 0


def _cmd_check_refs(args: argparse.Namespace) -> int:
    report = check_refs(Path(args.path), Path(args.env))
    text = render_refs(report, args.format)
    if args.output:
        _write_text(args.output, text)
        print(f"report written to {args.output}", file=sys.stderr)
    else:
        sys.stdout.write(text)
    if report.missing:
        return 1
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog=PROG,
        description=(
            "Compare and sync .env with .env.example without ever printing secret values, "
            "and check that env keys used in code are documented."
        ),
    )
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    sub = parser.add_subparsers(dest="command", metavar="COMMAND")

    p_diff = sub.add_parser(
        "diff",
        help="list key drift between .env and .env.example (no values are printed)",
        description=(
            "Compare keys in .env and .env.example. Values are never printed — findings show "
            "key names and inferred value types only. Exit 1 with --fail-on-drift when drift exists."
        ),
    )
    p_diff.add_argument("files", nargs="*", metavar="FILE", help="[.env] [.env.example]")
    p_diff.add_argument("--format", choices=["text", "json", "markdown"], default="text")
    p_diff.add_argument(
        "--fail-on-drift", action="store_true", help="exit 1 when drift findings exist"
    )
    p_diff.add_argument("--output", metavar="FILE", help="write the report to FILE")
    p_diff.set_defaults(func=_cmd_diff)

    p_sync = sub.add_parser(
        "sync",
        help="preview or write an updated .env.example (dry-run unless --write)",
        description=(
            "Add keys missing from .env.example with placeholders and replace secret-looking "
            "example values. Prints the generated .env.example to stdout (dry-run) unless "
            "--write or --output is given."
        ),
    )
    p_sync.add_argument("files", nargs="*", metavar="FILE", help="[.env] [.env.example]")
    group = p_sync.add_mutually_exclusive_group()
    group.add_argument("--write", action="store_true", help="update .env.example in place")
    group.add_argument("--output", metavar="FILE", help="write the generated example to FILE")
    p_sync.add_argument(
        "--keep-comments",
        action=argparse.BooleanOptionalAction,
        default=True,
        help="keep comment lines from .env.example (default: on; --no-keep-comments strips them)",
    )
    p_sync.add_argument(
        "--placeholder",
        choices=list(PLACEHOLDER_MODES),
        default="auto",
        help="placeholder style for generated values: auto (infer url/port/bool/token), "
        "key (YOUR_<KEY>), empty (\"\"), angle (<required>)",
    )
    p_sync.add_argument(
        "--prune", action="store_true", help="drop keys that exist only in .env.example"
    )
    p_sync.set_defaults(func=_cmd_sync)

    p_refs = sub.add_parser(
        "check-refs",
        help="find env keys used in code that are missing from .env.example",
        description=(
            "Scan source files under PATH for os.getenv / process.env style references and "
            "report keys missing from the env file (default: .env.example). Exit 1 when any "
            "key is missing."
        ),
    )
    p_refs.add_argument("path", nargs="?", default=".", metavar="PATH", help="file or directory (default: .)")
    p_refs.add_argument("--env", default=".env.example", metavar="FILE", help="env file to check against")
    p_refs.add_argument("--format", choices=["text", "json", "markdown"], default="text")
    p_refs.add_argument("--output", metavar="FILE", help="write the report to FILE")
    p_refs.set_defaults(func=_cmd_check_refs)

    sub.add_parser("version", help="print the version and exit")
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command == "version":
        print(f"{PROG} {__version__}")
        return 0
    if not hasattr(args, "func"):
        parser.print_help(sys.stderr)
        return 2
    try:
        return int(args.func(args))
    except EnvSyncError as exc:
        print(f"{PROG}: error: {exc}", file=sys.stderr)
        return 2
    except OSError as exc:
        print(f"{PROG}: error: {exc.strerror or exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
