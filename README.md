# env-example-sync

[![CI](https://github.com/partrita/env-example-sync/actions/workflows/ci.yml/badge.svg)](https://github.com/partrita/env-example-sync/actions/workflows/ci.yml)
[![GitHub release](https://img.shields.io/github/v/release/partrita/env-example-sync?color=blue)](https://github.com/partrita/env-example-sync/releases)
[![Rust 1.80+](https://img.shields.io/badge/rust-1.80%2B-orange.svg?logo=rust&logoColor=white)](Cargo.toml)
[![pure Rust](https://img.shields.io/badge/pure%20Rust-single%20binary-brightgreen.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow.svg)](LICENSE)

**Find the keys your `.env.example` is missing — and sync them safely — without ever printing a single secret value.**

`env-example-sync` is a pure Rust CLI (single static binary) that keeps `.env` and `.env.example` in step and checks that the
env keys your code actually reads are documented:

- **`diff`** — key drift between `.env` and `.env.example`: keys missing from the example, example values that still hold the
  real secret, secret-looking values left in the example, duplicate keys, and extra keys documented but not set. Findings show
  **key names and inferred value types only** — never values.
- **`sync`** — generate an updated `.env.example`: append missing keys with type-inferred placeholders, replace leaked
  secret-looking example values, keep comments and curated values. **Dry-run by default** — nothing is written without `--write`.
- **`check-refs`** — scan source code for `os.getenv` / `os.environ[...]` / `process.env.X` / `import.meta.env.X` /
  `os.Getenv` / `ENV[...]` / `System.getenv` / `${SHELL_VAR}` style references and report keys missing from `.env.example`.

- **Zero runtime dependencies** — one static binary; no Python, no libc, no config files (the only crate dependency is `regex`)
- **No secret leaves the process** — no value from `.env` is ever written to stdout, stderr, JSON, Markdown, or error messages
- **Safe by default** — `sync` is a dry-run unless `--write` / `--output` is given, and refuses to write over the `.env` file
- **CI-ready** — `0` ok · `1` drift / missing key (`--fail-on-drift`, `check-refs`) · `2` error; `text`, `json`, `markdown` reports
- **Deterministic** — sorted findings, stable output; `git diff --exit-code` works as a dogfood test

`env-example-sync` **v0.2.0 is a pure Rust rewrite (single static binary)**: same commands, same reports, same exit codes and
byte-identical output to v0.1.0 (version string aside), verified by a 283-case Python-vs-Rust parity harness (283/283
byte-identical). The v0.1.0 Python implementation is preserved at git tag `v0.1.0`.

<sub>v0.2.0 drops the Python runtime: `regex =1.13.2` is the only crate dependency (pure Rust, no C compiler, no build
scripts; 6 packages in `Cargo.lock`). The release asset is a statically linked x86_64 Linux musl binary (2.07 MB, stripped).</sub>

## Install

**Prebuilt static binary (Linux x86_64, musl — no libc, no Python):** download the
`env-example-sync-x86_64-unknown-linux-musl` asset from the
[v0.2.0 release](https://github.com/partrita/env-example-sync/releases/tag/v0.2.0), `chmod +x` it and run it:

```bash
curl -LO https://github.com/partrita/env-example-sync/releases/download/v0.2.0/env-example-sync-x86_64-unknown-linux-musl
chmod +x env-example-sync-x86_64-unknown-linux-musl
mv env-example-sync-x86_64-unknown-linux-musl ~/.local/bin/env-example-sync
env-example-sync version
```

**From source** (Rust 1.80+):

```bash
git clone https://github.com/partrita/env-example-sync && cd env-example-sync
cargo build --release                                   # target/release/env-example-sync
# or install into ~/.cargo/bin:
cargo install --path .
# or a static musl build:
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

## Quick start

```bash
# 1. what is out of sync between .env and .env.example? (defaults: .env  .env.example)
env-example-sync diff

# 2. fail CI when drift exists, and also dump a JSON artifact / a Markdown step summary
env-example-sync diff --fail-on-drift
env-example-sync diff --format json --output env-diff.json
env-example-sync diff --format markdown --output env-diff.md

# 3. preview the fixed .env.example (dry-run: prints the generated file to stdout, writes nothing)
env-example-sync sync

# 4. apply it in place, or save the preview to another file
env-example-sync sync --write
env-example-sync sync --output .env.example.preview

# 5. which keys does the code read that are not documented in .env.example?
env-example-sync check-refs src/
env-example-sync check-refs . --env .env.example --format json --output env-refs.json
```

## Demo (real output)

The repository ships [`examples/`](examples) with a dummy `.env.sample` (fake values only), a deliberately drifted
`.env.example.sample`, and `app.py` reading a few undocumented keys. Run [`examples/run_demo.sh`](examples/run_demo.sh) to
regenerate every committed example output.

`env-example-sync diff examples/.env.sample examples/.env.example.sample --fail-on-drift` (exit `1`):

```text
env-example-sync diff 0.2.0
  env     : examples/.env.sample (15 keys)
  example : examples/.env.example.sample (14 keys)

Summary
  in sync                   : 12
  missing in .env.example   : 2  (drift)
  same secret-looking value : 1  (drift)
  example looks like secret : 0  (warn)
  duplicate keys            : 1  (warn)
  extra in .env.example     : 1  (info)

SEVERITY  STATUS              KEY                     TYPE    DETAIL
DRIFT    missing_in_example  FEATURE_NEW_UI          bool    present in .env but absent from .env.example
DRIFT    missing_in_example  STRIPE_API_KEY          token   present in .env but absent from .env.example
DRIFT    same_value          SMTP_PASSWORD           token   example holds the same secret-looking value as .env
WARN     duplicate_in_env    LOG_LEVEL               string  defined more than once in .env (lines 8 and 19); last value wins
INFO     extra_in_example    OPTIONAL_ANALYTICS_KEY  token   documented in .env.example but not set in .env

Result: DRIFT — 3 drift finding(s), 1 warning(s), 1 info. Run `env-example-sync sync` to preview a fix for examples/.env.example.sample.
```

Notice that no value appears anywhere — only the key name, its line, and the inferred type (`token`, `bool`, `string`, ...).

`env-example-sync sync examples/.env.sample examples/.env.example.sample` (dry-run — stdout is the generated `.env.example`,
stderr carries the summary):

```text
# Copy this file to .env and fill in the placeholders.
# Demo example file — placeholders and safe examples only.

# Application
APP_NAME=YOUR_APP_NAME
ENV=development
PORT=8080
DEBUG=false
LOG_LEVEL=info

# Data stores
DATABASE_URL=postgres://user:password@localhost:5432/acme
REDIS_URL=redis://localhost:6379/0

# Auth
JWT_SECRET=YOUR_JWT_SECRET

# Mail
SMTP_HOST=smtp.example.com
SMTP_PORT=587
SMTP_USER=dev@example.com
SMTP_PASSWORD=YOUR_SMTP_PASSWORD

# Optional integrations
LEGACY_FLAG=false
OPTIONAL_ANALYTICS_KEY=YOUR_OPTIONAL_ANALYTICS_KEY
STRIPE_API_KEY=YOUR_STRIPE_API_KEY
FEATURE_NEW_UI=true
```

```text
$ env-example-sync sync examples/.env.sample examples/.env.example.sample >/dev/null
env-example-sync: dry-run — 2 key(s) added: STRIPE_API_KEY, FEATURE_NEW_UI; 1 value(s) replaced with placeholders: SMTP_PASSWORD (examples/.env.example.sample). Nothing written; re-run with --write to apply or --output FILE to save the preview.
```

`env-example-sync check-refs examples/app.py --env examples/.env.example.sample` (exit `1`):

```text
env-example-sync check-refs 0.2.0
  path : examples/app.py
  env  : examples/.env.example.sample (14 keys)

Scanned 1 file(s): 16 env reference(s), 16 unique key(s), 1 dynamic reference(s).

MISSING          AWS_BUCKET       examples/app.py:27
MISSING          FASTAPI_WORKERS  examples/app.py:29
MISSING          FEATURE_NEW_UI   examples/app.py:24
MISSING          SENTRY_DSN       examples/app.py:28

Unused in code (info): LEGACY_FLAG, OPTIONAL_ANALYTICS_KEY

Result: FAIL — 4 key(s) referenced in code are missing from examples/.env.example.sample.
```

The committed outputs are [`examples/diff.txt`](examples/diff.txt), [`examples/diff.md`](examples/diff.md),
[`examples/diff.json`](examples/diff.json), [`examples/sync_preview.env`](examples/sync_preview.env) and
[`examples/check_refs.txt`](examples/check_refs.txt).

## `diff`

```
env-example-sync diff [.env] [.env.example] [--format text|json|markdown] [--fail-on-drift] [--output FILE]
```

| Option | Meaning |
|---|---|
| `.env` | env file (default: `.env`); a single positional argument replaces only this one |
| `.env.example` | example file (default: `.env.example`) |
| `--format` | `text` (default), `json`, `markdown` |
| `--fail-on-drift` | exit `1` when drift findings exist (`missing_in_example`, `same_value`) |
| `--output FILE` | write the report to `FILE` instead of stdout |

Finding statuses:

| Status | Severity | Meaning |
|---|---|---|
| `missing_in_example` | drift | key is set in `.env` but absent from `.env.example` |
| `same_value` | drift | `.env.example` holds the same secret-looking value as `.env` |
| `example_looks_like_secret` | warn | `.env.example` value looks like a real credential even though it differs from `.env` |
| `duplicate_in_env` | warn | key defined more than once in `.env` (last value wins) |
| `duplicate_in_example` | warn | key defined more than once in `.env.example` |
| `extra_in_example` | info | documented in `.env.example` but not set in `.env` (usually optional) |

JSON shape:

```json
{
  "tool": "env-example-sync",
  "version": "0.2.0",
  "mode": "diff",
  "env_file": ".env",
  "example_file": ".env.example",
  "counts": {"env_keys": 15, "example_keys": 14, "in_sync": 12, "missing_in_example": 2,
             "extra_in_example": 1, "same_value": 1, "example_looks_like_secret": 0,
             "duplicate_in_env": 1, "duplicate_in_example": 0, "drift": 3, "warnings": 1, "info": 1},
  "drift": true,
  "passed": false,
  "findings": [
    {"key": "STRIPE_API_KEY", "status": "missing_in_example", "severity": "drift",
     "value_type": "token", "detail": "present in .env but absent from .env.example"}
  ]
}
```

## `sync`

```
env-example-sync sync [.env] [.env.example] [--write | --output FILE]
                     [--keep-comments | --no-keep-comments] [--placeholder auto|key|empty|angle]
                     [--prune]
```

| Option | Meaning |
|---|---|
| `--write` | update `.env.example` in place (mutually exclusive with `--output`) |
| `--output FILE` | write the generated example to `FILE` |
| *(neither)* | **dry-run**: the generated `.env.example` is printed to stdout, files are untouched; the summary goes to stderr |
| `--keep-comments` | keep comment lines from `.env.example` (default: on; `--no-keep-comments` strips them) |
| `--placeholder MODE` | style for generated values: `auto` (default, infer type), `key` (`YOUR_<KEY>`), `empty` (`""`), `angle` (`<required>`) |
| `--prune` | drop keys that exist only in `.env.example` |

What `sync` does, line by line on `.env.example`:

1. **keeps** existing placeholder values (`YOUR_*`, `<...>`, `""`, `example.com`, `localhost`, ...) and curated non-secret values;
2. **replaces** an example value that equals the real `.env` secret, or that looks like a secret on its own, with a generated placeholder;
3. **appends** keys present in `.env` but missing from `.env.example`, in `.env` order, using `--placeholder`;
4. never copies a value from `.env` into the output — it only uses the value's *shape* to pick a placeholder.

Placeholders generated by `--placeholder auto`:

| Inferred type | Example `.env` value shape | Generated placeholder |
|---|---|---|
| `url` | `https://api.acme.io` / `postgres://u:p@host/db` | `https://example.com` / `postgres://example.com` |
| `port` | `PORT=3000` | `8080` |
| `int` / `float` | `WORKERS=4`, `RATIO=0.25` | `0`, `0.0` |
| `bool` | `DEBUG=true` | `true` |
| `email` | `dev@acme.io` | `you@example.com` |
| `json` | `{"a": 1}` | `{}` |
| `path` | `/var/log/acme` | `/path/to/log-dir` |
| `token` | `sk_live_...`, `JWT_SECRET=...`, long random strings | `YOUR_<KEY>` |
| `host` | `localhost` / `api.internal.acme.io:8443` | `localhost` |
| `empty` / `string` | anything else | `YOUR_<KEY>` |

Safety guards: `sync` refuses (exit `2`) when `.env` and `.env.example` resolve to the same file, and `--output` refuses
to write over the `.env` file.

## `check-refs`

```
env-example-sync check-refs [PATH] [--env FILE] [--format text|json|markdown] [--output FILE]
```

| Option | Meaning |
|---|---|
| `PATH` | file or directory to scan recursively (default: `.`); skips `.git`, `node_modules`, `.venv`, `dist`, `build`, caches, hidden directories |
| `--env FILE` | env file to check against (default: `.env.example`) |
| `--format` | `text` (default), `json`, `markdown` |
| `--output FILE` | write the report to `FILE` |

Recognised reference patterns:

| Language (extensions) | Patterns |
|---|---|
| Python (`.py`, `.pyw`) | `os.getenv("K")`, `getenv("K")`, `os.environ.get/setdefault/pop("K")`, `os.environ["K"]`, `environ.get("K")`, `environ["K"]` |
| JS / TS (`.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.vue`, `.svelte`) | `process.env.K`, `process.env["K"]`, `import.meta.env.K`, `import.meta.env["K"]`, `Deno.env.get("K")`, `const { A, B: alias } = process.env` |
| Go (`go`) | `os.Getenv("K")`, `os.LookupEnv("K")` |
| Ruby (`rb`) | `ENV["K"]`, `ENV.fetch("K")` |
| PHP (`php`) | `getenv("K")`, `$_ENV["K"]` |
| Java / Kotlin (`.java`, `.kt`, `.kts`) | `System.getenv("K")` |
| Shell (`.sh`, `.bash`, `.zsh`) | `${UPPER_KEY}`, `${UPPER_KEY:-default}`, `$UPPER_KEY` — shell built-ins and variables assigned in the same script are ignored |

Comments (`#`, `//`, `/* ... */`) are blanked out before scanning (offsets and line numbers are preserved). Dynamic lookups
such as `os.getenv(name)` or `process.env[k]` are counted as `dynamic_refs` instead of being reported as missing keys.
Keys documented in the env file but never referenced in code are listed under `unused` as info only.

## Security model

- **`.env` values are read into memory only to classify their shape and detect placeholders.** They are never formatted into
  any output: `diff`, `sync`, `check-refs`, every `--format`, every `--output` file, and every error message (parser errors
  name the key and line only).
- **Secret heuristics**: key names containing `SECRET`, `TOKEN`, `PASSWORD`, `PASSWD`, `PWD`, `AUTH`, `CREDENTIAL`,
  `SIGNATURE`, `PRIVATEKEY`, ... or `*_API_KEY` / `*_ACCESS_KEY`; value prefixes (`sk_live_`, `sk_test_`, `pk_live_`,
  `ghp_`, `github_pat_`, `xoxb-`, `AKIA`, `AIza`, `glpat-`, `npm_`, `SG.`, JWT `eyJ...`); 32+ char hex; 24+ char
  high-entropy strings; URLs with embedded `user:password@`.
- **Placeholder detection** keeps safe example values (`YOUR_*`, `<required>`, `${VAR}`, `changeme`, `example.com`,
  `localhost`, ...) from being flagged.
- The demo script itself greps the generated outputs for the dummy sample secrets and fails if one leaks.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | ok — no drift (or `--fail-on-drift` not set), no missing keys |
| `1` | `diff --fail-on-drift` found drift, or `check-refs` found keys missing from the env file |
| `2` | error — missing file/directory, parse error, invalid option, unwritable output, unsafe write target |

## Benchmarks (Python v0.1.0 → Rust v0.2.0)

Warm median of 3 runs after one warm-up run, same machine, same inputs, synthetic seed-20261230 datasets. Every run also
checked byte-identical output (stdout, stderr, exit code) between the two implementations:

| Case | Python v0.1.0 | Rust v0.2.0 | Speed-up |
|---|---:|---:|---:|
| `diff` 25k-key `.env` pair — text (477 KB report) | 0.237 s | 0.093 s | 2.56× |
| `diff` 25k-key pair — JSON (873 KB) | 0.237 s | 0.096 s | 2.47× |
| `diff` 25k-key pair — Markdown | 0.224 s | 0.101 s | 2.22× |
| `diff` 25k-key pair — `--fail-on-drift` | 0.224 s | 0.089 s | 2.53× |
| `diff` 15k-key sync-heavy pair — text | 0.148 s | 0.060 s | 2.48× |
| `sync` 15k-key pair — dry-run preview (`auto`) | 0.149 s | 0.066 s | 2.25× |
| `sync` 15k-key pair — dry-run preview (`--placeholder key`) | 0.147 s | 0.065 s | 2.27× |
| `sync` 25k-key pair — `--prune --no-keep-comments` | 0.240 s | 0.137 s | 1.75× |
| `check-refs` 2,100-file / 1.16 MB source tree (11,632 refs) — text | 0.181 s | 0.065 s | 2.81× |
| `check-refs` 2,100-file tree — JSON (1.06 MB) | 0.215 s | 0.069 s | 3.09× |
| `check-refs` 2,100-file tree — Markdown | 0.184 s | 0.065 s | 2.83× |
| `version` (process startup) | 0.038 s | 0.0005 s | 72.8× |

Datasets: 25,000-key `.env` + `.env.example` pairs with URLs, ports, booleans, JSON, tokens, leaked secrets, duplicates and
comments; a 2,100-file source tree across Python, JS/TS, Go, Ruby, PHP, Java and shell with ~11.6k env references. The
dominant win in real use is startup: the Rust binary launches in well under a millisecond.

## Parity with v0.1.0

- A Python-vs-Rust parity harness (`parity_results_env_example_sync.json`, kept with the migration notes) ran **283 cases**
  comparing stdout, stderr, exit code and every generated file: **283/283 byte-identical, 0 mismatches**. Cases cover the
  full argparse surface (`--help`, sub-command help, `--version`, invalid choices, missing values, `--output`/`--write`
  mutual exclusion, `--` handling, unknown flags), parser edge cases (quotes, multi-line values, escapes, BOM, CRLF, lone
  CR, Unicode whitespace, invalid UTF-8), every diff/sync/check-refs status and option, 30 seeded fuzz `.env` pairs and
  fuzz source files across all seven languages, and secret-leak sweeps on every output and error path.
- Deliberate difference: long options must be spelled out in full — argparse's unambiguous-prefix abbreviation (e.g.
  `--form` for `--format`) is not supported and is reported as `unrecognized arguments`. All error texts are otherwise
  verbatim argparse messages.
- Text files are decoded like Python `Path.read_text()` (UTF-8, universal newlines: CRLF and lone CR become LF).
- Outputs are produced by an in-crate Python-compatible JSON serializer and text helpers (`splitlines`, `strip`, `repr`,
  `PurePosixPath` normalisation) so JSON/Markdown/text render byte-for-byte the same.

## CI

A ready-to-use GitHub Actions workflow for the Rust project lives at [`ci/ci.yml`](ci/ci.yml) (`cargo fmt --check`, clippy
with `-D warnings`, tests, release build, CLI exit-code smoke tests, dogfood diff of the committed examples, static musl
build). GitHub Apps without `workflows` permission cannot push `.github/workflows/`, so copy it from the GitHub web UI:

```bash
mkdir -p .github/workflows && cp ci/ci.yml .github/workflows/ci.yml
```

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test            # 117 tests (unit + integration: parser, infer, diff, sync, refs, CLI, examples)
cargo build --release
bash examples/run_demo.sh   # regenerate the committed example outputs (uses target/release binary by default)
```

## How this project is tested

- **Parser**: keys, `export`, comments (leading/inline), single/double quotes, escapes, multi-line values, duplicates
  (last wins, first position kept), BOM/CRLF/Unicode whitespace, error messages that name only the key and line.
- **Inference & secret heuristics**: every inferred type, placeholder recognition, token/hex/entropy/JWT/URL-password
  detection, key-name rules, all placeholder modes, never echoing a secret value.
- **Diff / sync / check-refs**: classification, counts, sorting, rendering in text/JSON/Markdown, Markdown escaping,
  dry-run defaults, `--write`/`--output`/`--prune`/`--no-keep-comments`, same-file and overwrite guards.
- **CLI (real binary)**: every exit code (`0`/`1`/`2`), argparse error texts, mutually exclusive options, unwritable output
  parent creation, invalid UTF-8, secret-leak sweep over all commands and formats.
- **Dogfood**: the committed `examples/diff.{txt,md,json}`, `sync_preview.env` and `check_refs.txt` must match fresh runs
  byte-for-byte, and `examples/run_demo.sh` must succeed.

## License

MIT — see [LICENSE](LICENSE).
