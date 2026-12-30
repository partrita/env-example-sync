#!/usr/bin/env bash
# Regenerate the committed example outputs from examples/.env.sample, examples/.env.example.sample and examples/app.py.
# Used by CI to dogfood the CLI: after running, `git diff --exit-code -- examples/` must be clean.
# Every value in the sample files is a fake dummy — no real secret is ever printed.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ -n "${ENV_EXAMPLE_SYNC_BIN:-}" ]; then
  BIN="$ENV_EXAMPLE_SYNC_BIN"
elif command -v env-example-sync >/dev/null 2>&1; then
  BIN="env-example-sync"
elif [ -x target/release/env-example-sync ]; then
  BIN="target/release/env-example-sync"
else
  BIN="cargo run --quiet --release --"
fi

run() {
  $BIN "$@"
}

expect_exit() {
  # expect_exit <expected code> <command...>
  local expected="$1"
  shift
  local status=0
  run "$@" >/dev/null 2>&1 || status=$?
  if [ "$status" -ne "$expected" ]; then
    echo "::error::expected exit $expected from '$*' but got $status" >&2
    exit 1
  fi
}

ENV_FILE="examples/.env.sample"
EXAMPLE_FILE="examples/.env.example.sample"

# diff: 3 drift findings (2 missing_in_example + 1 same_value), 1 warning (duplicate), 1 info -> exit 1 with --fail-on-drift
expect_exit 1 diff "$ENV_FILE" "$EXAMPLE_FILE" --fail-on-drift
run diff "$ENV_FILE" "$EXAMPLE_FILE" --format text --output examples/diff.txt
run diff "$ENV_FILE" "$EXAMPLE_FILE" --format markdown --output examples/diff.md
run diff "$ENV_FILE" "$EXAMPLE_FILE" --format json --output examples/diff.json

# sync (dry-run): generated .env.example goes to stdout, summary to stderr. Nothing is modified.
run sync "$ENV_FILE" "$EXAMPLE_FILE" >examples/sync_preview.env 2>/dev/null

# check-refs: 4 keys used in app.py are missing from .env.example -> exit 1
expect_exit 1 check-refs examples/app.py --env "$EXAMPLE_FILE"
run check-refs examples/app.py --env "$EXAMPLE_FILE" --format text --output examples/check_refs.txt || [ $? -eq 1 ]

# Guard: the real .env values must never appear in any generated output.
for secret in localdevpw 0123456789abcdef dev-only-smtp-password sk_test_demo_not_a_real_key; do
  if grep -rq -- "$secret" examples/diff.txt examples/diff.md examples/diff.json examples/sync_preview.env examples/check_refs.txt; then
    echo "::error::secret-like demo value leaked into an example output ($secret)" >&2
    exit 1
  fi
done

echo "examples regenerated: diff.txt diff.md diff.json sync_preview.env check_refs.txt"
