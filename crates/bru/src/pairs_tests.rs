use super::parse_pairs;

#[test]
fn parses_plain_and_quoted_keys() {
    let pairs = parse_pairs("content-type: application/json\n\"colon:key\": value");
    assert_eq!(pairs.len(), 2);
    assert_eq!(pairs[0].name, "content-type");
    assert_eq!(pairs[1].name, "colon:key");
}

#[test]
fn parses_disabled_and_expression_markers() {
    let pairs = parse_pairs("~message: hello\n@orderNumber: $res.body.id");
    assert!(!pairs[0].enabled);
    assert!(!pairs[0].expression);
    assert!(pairs[1].expression);
    assert!(pairs[1].enabled);
}

#[test]
fn parses_disabled_expression() {
    let pairs = parse_pairs("~@transactionId: $res.body.id");
    assert!(!pairs[0].enabled);
    assert!(pairs[0].expression);
}

#[test]
fn parses_escaped_quotes() {
    let pairs = parse_pairs("\"nested escaped \\\"quote\\\"\": allowed");
    assert_eq!(pairs[0].name, "nested escaped \"quote\"");
}

#[test]
fn parses_annotations_onto_following_pair() {
    let pairs = parse_pairs("@description(\"the token\")\nkey: value");
    assert_eq!(pairs[0].name, "key");
    assert_eq!(pairs[0].description.as_deref(), Some("the token"));
}

#[test]
fn parses_list_blocks() {
    let pairs = parse_pairs("tags: [\n  foo\n  bar\n]");
    assert_eq!(
        pairs[0].list.clone().unwrap_or_default(),
        vec!["foo".to_string(), "bar".to_string()]
    );
}

#[test]
fn parses_multiline_text_values() {
    let pairs = parse_pairs("body: '''\n  line one\n  line two\n'''");
    assert_eq!(pairs[0].value, "line one\nline two");
}

#[test]
fn ignores_lines_without_separator() {
    let pairs = parse_pairs("just-a-flag\nkey: value");
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].name, "key");
}
