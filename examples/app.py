"""Demo application code for `env-example-sync check-refs`.

Every key read here goes through os.getenv / os.environ. Values are dummy
demo strings only — nothing in this file is a real credential.
"""

import os

APP_NAME = os.getenv("APP_NAME", "acme-docs")
ENV = os.getenv("ENV", "development")
PORT = int(os.getenv("PORT", "3000"))
DEBUG = os.getenv("DEBUG", "false").lower() == "true"
LOG_LEVEL = os.environ.get("LOG_LEVEL", "info")

DATABASE_URL = os.environ["DATABASE_URL"]
REDIS_URL = os.getenv("REDIS_URL")
JWT_SECRET = os.getenv("JWT_SECRET")

SMTP_HOST = os.getenv("SMTP_HOST")
SMTP_PORT = int(os.environ.get("SMTP_PORT", "587"))
SMTP_USER = os.getenv("SMTP_USER")
SMTP_PASSWORD = os.environ.get("SMTP_PASSWORD")

FEATURE_NEW_UI = os.getenv("FEATURE_NEW_UI", "false") == "true"

# These three keys are read in code but are not documented in .env.example yet.
AWS_BUCKET = os.getenv("AWS_BUCKET")
SENTRY_DSN = os.environ.get("SENTRY_DSN")
FASTAPI_WORKERS = int(os.getenv("FASTAPI_WORKERS", "2"))

# Commented-out code is ignored by check-refs:
# os.getenv("COMMENTED_OUT_KEY")

# Dynamic lookups are counted as "dynamic references", not reported as missing keys.
_DYNAMIC_NAME = "PREFIX_VALUE"
_DYNAMIC = os.getenv(_DYNAMIC_NAME)
