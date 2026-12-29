"""Error types. Every message raised through these types must stay free of secret values."""

from __future__ import annotations


class EnvSyncError(Exception):
    """User-facing error (exit code 2). Messages never include .env values."""


class EnvParseError(EnvSyncError):
    """An .env file could not be parsed. Messages name the key and line only."""
