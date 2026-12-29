## env-example-sync diff

- **env**: `examples/.env.sample` (15 keys)
- **example**: `examples/.env.example.sample` (14 keys)
- **result**: DRIFT — 3 drift, 1 warning(s), 1 info

| Check | Count |
| --- | ---: |
| in sync | 12 |
| missing in .env.example (drift) | 2 |
| same secret-looking value (drift) | 1 |
| example looks like secret (warn) | 0 |
| duplicate keys (warn) | 1 |
| extra in .env.example (info) | 1 |

| Severity | Status | Key | Type | Detail |
| --- | --- | --- | --- | --- |
| drift | missing_in_example | `FEATURE_NEW_UI` | bool | present in .env but absent from .env.example |
| drift | missing_in_example | `STRIPE_API_KEY` | token | present in .env but absent from .env.example |
| drift | same_value | `SMTP_PASSWORD` | token | example holds the same secret-looking value as .env |
| warn | duplicate_in_env | `LOG_LEVEL` | string | defined more than once in .env (lines 8 and 19); last value wins |
| info | extra_in_example | `OPTIONAL_ANALYTICS_KEY` | token | documented in .env.example but not set in .env |
