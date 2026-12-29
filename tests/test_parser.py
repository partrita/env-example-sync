import pytest

from env_example_sync.errors import EnvParseError
from env_example_sync.parser import parse_env


def test_basic_entries_comments_and_blank_lines():
    text = "# header comment\n\nAPP_NAME=acme\nPORT=8080\n"
    parsed = parse_env(text)
    assert [(e.key, e.value, e.line) for e in parsed.entries] == [
        ("APP_NAME", "acme", 3),
        ("PORT", "8080", 4),
    ]
    assert parsed.keys == ["APP_NAME", "PORT"]
    assert parsed.duplicates == []


def test_export_prefix_and_spaces_around_equals():
    parsed = parse_env("export API_URL = https://api.example.com\n")
    entry = parsed.entries[0]
    assert entry.key == "API_URL"
    assert entry.value == "https://api.example.com"


def test_inline_comment_needs_whitespace_before_hash():
    parsed = parse_env("COLOR=#ff0000\nOTHER=value # trailing note\n")
    assert parsed.entries[0].value == "#ff0000"
    assert parsed.entries[0].comment is None
    assert parsed.entries[1].value == "value"
    assert parsed.entries[1].comment == "trailing note"


def test_double_quoted_value_escapes():
    parsed = parse_env('MSG="line1\\nline2 \\"quoted\\" \\\\ end \\$5"\n')
    assert parsed.entries[0].value == 'line1\nline2 "quoted" \\ end $5'
    assert parsed.entries[0].quote == '"'


def test_double_quoted_comment_after_quote():
    parsed = parse_env('KEY="a b" # note\n')
    assert parsed.entries[0].value == "a b"
    assert parsed.entries[0].comment == "note"


def test_single_quoted_value_is_literal():
    parsed = parse_env("KEY='a\\nb # not comment' # note\n")
    assert parsed.entries[0].value == "a\\nb # not comment"
    assert parsed.entries[0].comment == "note"


def test_multiline_double_quoted_value():
    text = 'CERT="line1\nline2\nline3"\nNEXT=1\n'
    parsed = parse_env(text)
    assert parsed.entries[0].value == "line1\nline2\nline3"
    assert parsed.entries[0].line == 1
    assert parsed.entries[1].key == "NEXT"
    assert parsed.entries[1].line == 4


def test_empty_value_and_empty_quotes():
    parsed = parse_env('A=\nB=""\nC=\'\'\n')
    assert [e.value for e in parsed.entries] == ["", "", ""]


def test_duplicates_recorded_and_last_wins():
    parsed = parse_env("LOG_LEVEL=debug\nA=1\nLOG_LEVEL=info\n")
    assert parsed.duplicates == [("LOG_LEVEL", 1, 3)]
    mapping = parsed.mapping()
    assert mapping["LOG_LEVEL"].value == "info"
    assert mapping["LOG_LEVEL"].line == 3
    assert parsed.keys == ["LOG_LEVEL", "A"]


def test_invalid_line_error_never_contains_the_value():
    secret = "TOPSECRET_VALUE_123456"
    with pytest.raises(EnvParseError) as excinfo:
        parse_env(f"GOOD=1\njust some text with {secret}\n")
    message = str(excinfo.value)
    assert "line 2" in message
    assert "expected KEY=VALUE" in message
    assert secret not in message


def test_unterminated_quote_error_never_contains_the_value():
    secret = "TOPSECRET_UNTERMINATED_456789"
    with pytest.raises(EnvParseError) as excinfo:
        parse_env(f'API_KEY="{secret}\nOTHER=1\n')
    message = str(excinfo.value)
    assert "line 1" in message
    assert "API_KEY" in message
    assert "unterminated" in message
    assert secret not in message


def test_text_after_closing_quote_error_never_contains_the_value():
    secret = "TOPSECRET_TRAILING_789"
    with pytest.raises(EnvParseError) as excinfo:
        parse_env(f'API_KEY="{secret}" junk\n')
    message = str(excinfo.value)
    assert "API_KEY" in message
    assert "closing quote" in message
    assert secret not in message


def test_multiple_errors_are_joined():
    with pytest.raises(EnvParseError) as excinfo:
        parse_env("A=1\nnot a pair\nB=\"unterminated\n")
    message = str(excinfo.value)
    assert "line 2" in message
    assert "line 3" in message
