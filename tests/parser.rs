//! Parser tests ported from the v0.1.0 pytest suite.

use env_example_sync::parser::parse_env;

#[test]
fn test_basic_entries_comments_and_blank_lines() {
    let text = "# header comment\n\nAPP_NAME=acme\nPORT=8080\n";
    let parsed = parse_env(text).unwrap();
    let entries: Vec<(String, String, usize)> = parsed
        .entries
        .iter()
        .map(|e| (e.key.clone(), e.value.clone(), e.line))
        .collect();
    assert_eq!(
        entries,
        vec![
            ("APP_NAME".to_string(), "acme".to_string(), 3),
            ("PORT".to_string(), "8080".to_string(), 4),
        ]
    );
    assert_eq!(
        parsed.keys(),
        vec!["APP_NAME".to_string(), "PORT".to_string()]
    );
    assert!(parsed.duplicates.is_empty());
}

#[test]
fn test_export_prefix_and_spaces_around_equals() {
    let parsed = parse_env("export API_URL = https://api.example.com\n").unwrap();
    let entry = &parsed.entries[0];
    assert_eq!(entry.key, "API_URL");
    assert_eq!(entry.value, "https://api.example.com");
}

#[test]
fn test_inline_comment_needs_whitespace_before_hash() {
    let parsed = parse_env("COLOR=#ff0000\nOTHER=value # trailing note\n").unwrap();
    assert_eq!(parsed.entries[0].value, "#ff0000");
    assert_eq!(parsed.entries[0].comment, None);
    assert_eq!(parsed.entries[1].value, "value");
    assert_eq!(parsed.entries[1].comment.as_deref(), Some("trailing note"));
}

#[test]
fn test_double_quoted_value_escapes() {
    let parsed = parse_env("MSG=\"line1\\nline2 \\\"quoted\\\" \\\\ end \\$5\"\n").unwrap();
    assert_eq!(parsed.entries[0].value, "line1\nline2 \"quoted\" \\ end $5");
    assert_eq!(parsed.entries[0].quote, Some('"'));
}

#[test]
fn test_double_quoted_comment_after_quote() {
    let parsed = parse_env("KEY=\"a b\" # note\n").unwrap();
    assert_eq!(parsed.entries[0].value, "a b");
    assert_eq!(parsed.entries[0].comment.as_deref(), Some("note"));
}

#[test]
fn test_single_quoted_value_is_literal() {
    let parsed = parse_env("KEY='a\\nb # not comment' # note\n").unwrap();
    assert_eq!(parsed.entries[0].value, "a\\nb # not comment");
    assert_eq!(parsed.entries[0].comment.as_deref(), Some("note"));
}

#[test]
fn test_multiline_double_quoted_value() {
    let text = "CERT=\"line1\nline2\nline3\"\nNEXT=1\n";
    let parsed = parse_env(text).unwrap();
    assert_eq!(parsed.entries[0].value, "line1\nline2\nline3");
    assert_eq!(parsed.entries[0].line, 1);
    assert_eq!(parsed.entries[1].key, "NEXT");
    assert_eq!(parsed.entries[1].line, 4);
}

#[test]
fn test_empty_value_and_empty_quotes() {
    let parsed = parse_env("A=\nB=\"\"\nC=''\n").unwrap();
    let values: Vec<&str> = parsed.entries.iter().map(|e| e.value.as_str()).collect();
    assert_eq!(values, vec!["", "", ""]);
}

#[test]
fn test_duplicates_recorded_and_last_wins() {
    let parsed = parse_env("LOG_LEVEL=debug\nA=1\nLOG_LEVEL=info\n").unwrap();
    assert_eq!(parsed.duplicates, vec![("LOG_LEVEL".to_string(), 1, 3)]);
    let mapping = parsed.mapping();
    let entry = mapping
        .iter()
        .find(|(k, _)| k == "LOG_LEVEL")
        .map(|(_, e)| e)
        .unwrap();
    assert_eq!(entry.value, "info");
    assert_eq!(entry.line, 3);
    assert_eq!(
        parsed.keys(),
        vec!["LOG_LEVEL".to_string(), "A".to_string()]
    );
}

#[test]
fn test_invalid_line_error_never_contains_the_value() {
    let secret = "TOPSECRET_VALUE_123456";
    let err = parse_env(&format!("GOOD=1\njust some text with {secret}\n")).unwrap_err();
    let message = err.to_string();
    assert!(message.contains("line 2"));
    assert!(message.contains("expected KEY=VALUE"));
    assert!(!message.contains(secret));
}

#[test]
fn test_unterminated_quote_error_never_contains_the_value() {
    let secret = "TOPSECRET_UNTERMINATED_456789";
    let err = parse_env(&format!("API_KEY=\"{secret}\nOTHER=1\n")).unwrap_err();
    let message = err.to_string();
    assert!(message.contains("line 1"));
    assert!(message.contains("API_KEY"));
    assert!(message.contains("unterminated"));
    assert!(!message.contains(secret));
}

#[test]
fn test_text_after_closing_quote_error_never_contains_the_value() {
    let secret = "TOPSECRET_TRAILING_789";
    let err = parse_env(&format!("API_KEY=\"{secret}\" junk\n")).unwrap_err();
    let message = err.to_string();
    assert!(message.contains("API_KEY"));
    assert!(message.contains("closing quote"));
    assert!(!message.contains(secret));
}

#[test]
fn test_multiple_errors_are_joined() {
    let err = parse_env("A=1\nnot a pair\nB=\"unterminated\n").unwrap_err();
    let message = err.to_string();
    assert!(message.contains("line 2"));
    assert!(message.contains("line 3"));
    assert!(message.contains("; "));
}

#[test]
fn test_unicode_whitespace_and_bom_handling() {
    // NBSP around the key/value is stripped like Python str.strip().
    let parsed = parse_env("A\u{00a0}=1\nB=2\u{00a0}#nb\n").unwrap();
    assert_eq!(parsed.entries[0].key, "A");
    assert_eq!(parsed.entries[0].value, "1");
    assert_eq!(parsed.entries[1].value, "2");
    assert_eq!(parsed.entries[1].comment.as_deref(), Some("nb"));
}

#[test]
fn test_quoted_hash_and_empty_comment_after_quote() {
    let parsed = parse_env("A=\"x\" #comment\nB='y'#nospace\nC=\"z\"   #   spaced   \n").unwrap();
    assert_eq!(parsed.entries[0].value, "x");
    assert_eq!(parsed.entries[0].comment.as_deref(), Some("comment"));
    assert_eq!(parsed.entries[1].value, "y");
    assert_eq!(parsed.entries[1].comment.as_deref(), Some("nospace"));
    assert_eq!(parsed.entries[2].comment.as_deref(), Some("spaced"));
}
