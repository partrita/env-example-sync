# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-30

### Changed

- **Rewritten in pure Rust** — the CLI is now a single statically linked binary (x86_64 Linux musl, 2,073,336 B /
  2.07 MB, stripped, static-pie) with only one pure-Rust dependency (`regex =1.13.2`; 6 packages in `Cargo.lock`; no C
  compiler, no Python runtime, no libc needed). The v0.1.0 Python implementation remains in git history at tag `v0.1.0`.
- CLI parity preserved 1:1: `diff`, `sync`, `check-refs`, `version`, `--version`, `--help`, verbatim argparse help/usage
  texts, argparse error messages and exit codes (`0` ok · `1` drift / missing key · `2` error), all three report formats,
  and JSON output with identical structure and number formatting. Verified by a **283-case Python-vs-Rust parity
  harness: 283/283 byte-identical** (stdout, stderr, exit code and generated files; 0 mismatches) — argparse surface,
  parser edge cases (quotes, escapes, multi-line values, BOM, CRLF, lone CR, Unicode whitespace, invalid UTF-8), 30 seeded
  fuzz `.env` pairs, fuzz source files across Python/JS/Go/Ruby/PHP/Java/shell, symlinks and secret-leak sweeps.
- Deliberate difference: long options must be spelled out in full (argparse's unambiguous-prefix abbreviation, e.g.
  `--form` for `--format`, is reported as `unrecognized arguments`).
- Text input is decoded like Python `Path.read_text()`: UTF-8 with universal newlines (CRLF and lone CR become LF).
- In-crate Python-compatible JSON serializer and text helpers (`str.splitlines`, `strip`, `repr(str)`, `PurePosixPath`
  normalisation) keep text/Markdown/JSON output byte-identical.
- Performance: 1.75×–3.1× faster than v0.1.0 on 25k-key `diff`/`sync` runs and 2,100-file `check-refs` trees, 72.8× faster
  on `version` / process startup (warm median of 3 runs, parity-checked).
- Python packaging removed (`pyproject.toml`, `src/env_example_sync/`, pytest suite); the pytest suite (117 tests) was
  ported to Rust integration tests under `tests/`. Example outputs regenerated with the v0.2.0 binary (version string
  only). `ci/ci.yml` is now a Rust CI workflow; README updated with Rust install, benchmark table and parity notes.

## [0.1.0] - 2026-12-29

### Added

- `env-example-sync diff [.env] [.env.example] [--format text|json|markdown] [--fail-on-drift] [--output FILE]` —
  key-drift report between `.env` and `.env.example` that prints **key names and inferred value types only**
  (no value ever reaches stdout, stderr, JSON, Markdown or an output file).
- Finding statuses: `missing_in_example` (drift), `same_value` (drift, the example still holds the secret-looking value from
  `.env`), `example_looks_like_secret` (warn), `duplicate_in_env` (warn), `duplicate_in_example` (warn),
  `extra_in_example` (info); findings sorted by severity, status, key; `counts` block plus `drift` / `passed` flags in JSON.
- Dependency-free `.env` parser: `KEY=VALUE`, optional `export`, full-line and inline `#` comments (whitespace required before
  `#`), single/double quoted values, multi-line quoted values, double-quote escapes (`\n`, `\r`, `\t`, `\"`, `\\`, `\$`),
  duplicate-key tracking (last value wins). Parse errors name the line and key only — never the value.
- Value-shape inference: `empty`, `bool`, `url`, `email`, `json`, `path`, `port`, `int`, `float`, `token`, `host`, `string`.
- Secret heuristics (`looks_secret`): secret key names (`SECRET`, `TOKEN`, `PASSWORD`, `PWD`, `AUTH`, `CREDENTIAL`,
  `SIGNATURE`, `*_API_KEY`, `*_ACCESS_KEY`, ...), token prefixes (`sk_live_`, `sk_test_`, `pk_*`, `ghp_`, `github_pat_`,
  `xoxb-`, `AKIA`, `AIza`, `glpat-`, `npm_`, `SG.`, JWT `eyJ...`), 32+ char hex, 24+ char high-entropy strings, URLs with
  embedded `user:password@`.
- Placeholder detection (`YOUR_*`, `<required>`, `${VAR}`, `{{ ... }}`, `changeme`, `example`, `dummy`, `xxx`, `****`,
  `example.com`, `localhost`, ...).
- `env-example-sync sync [.env] [.env.example] [--write | --output FILE] [--keep-comments | --no-keep-comments]
  [--placeholder auto|key|empty|angle] [--prune]` — generates an updated `.env.example`: appends missing keys with
  type-inferred placeholders, replaces leaked/secret-looking example values, keeps comments, ordering and curated values,
  never copies a `.env` value. **Dry-run by default** (generated example to stdout, summary to stderr); `--write` updates in
  place; `--output FILE` saves the preview. Refuses to treat the same file as both, or to write the output over `.env`.
- `env-example-sync check-refs [PATH] [--env FILE] [--format text|json|markdown] [--output FILE]` — scans source code for env
  references and reports keys missing from the env file (default `.env.example`): Python (`os.getenv`, `getenv`,
  `os.environ.get/setdefault/pop`, `os.environ[...]`, `environ[...]`), JS/TS (`process.env.K`, `process.env["K"]`,
  `import.meta.env.K`, `Deno.env.get`, destructuring `const { A, B } = process.env`), Go (`os.Getenv`, `os.LookupEnv`),
  Ruby (`ENV[]`, `ENV.fetch`), PHP (`getenv`, `$_ENV[]`), Java/Kotlin (`System.getenv`), Shell (`${UPPER}`, `$UPPER`,
  built-ins and script-local assignments ignored). Comments are blanked before scanning with offsets preserved; dynamic
  lookups are counted as `dynamic_refs`; env keys never referenced are listed as `unused` info.
- Reports: aligned `text`, GitHub Step Summary-ready `markdown`, and `json` for all three commands; `--output FILE`.
- Exit codes: `0` ok, `1` drift under `--fail-on-drift` or missing keys in `check-refs`, `2` error (missing file/directory,
  parse error, invalid option, unwritable output, unsafe write target).
- `env-example-sync version`, `--version`, `--help`, `python -m env_example_sync`.
- Demo assets under `examples/`: dummy `.env.sample`, drifted `.env.example.sample`, `app.py`, `run_demo.sh` and committed
  outputs `diff.txt`, `diff.md`, `diff.json`, `sync_preview.env`, `check_refs.txt` — plus a leak guard that greps the
  generated outputs for the dummy secrets.
- Test suite (`pytest`) covering parser, inference/placeholders/secrets, diff, sync, reference scanning, CLI exit codes and
  formats, committed-example dogfooding, and a sweep asserting the secret value never appears in any command output.
- CI workflow template in `ci/ci.yml` (Python 3.10–3.13, ruff, pytest, demo diff, build).

[0.1.0]: https://github.com/partrita/env-example-sync/releases/tag/v0.1.0
