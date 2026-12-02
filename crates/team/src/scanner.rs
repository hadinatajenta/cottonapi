use cottonapi_core::Collection;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::secrets::redact_secret_values;

const MIN_TOKEN_LENGTH: usize = 8;
const LONG_KEY_MIN_LENGTH: usize = 32;
const PREVIEW_EDGE_LENGTH: usize = 4;
const BEARER_KEYWORD: &str = "bearer";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FindingKind {
    Jwt,
    BearerToken,
    LongKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SecretFinding {
    pub location: String,
    pub kind: FindingKind,
    pub preview: String,
}

impl SecretFinding {
    fn new(location: &str, kind: FindingKind, token: &str) -> Self {
        Self {
            location: location.to_string(),
            kind,
            preview: preview_of(token),
        }
    }
}

pub fn scan_text(location: &str, text: &str) -> Vec<SecretFinding> {
    let mut findings = BTreeSet::new();

    for (start, end) in candidate_spans(text) {
        let Some(candidate) = text.get(start..end) else {
            continue;
        };

        if is_jwt(candidate) {
            findings.insert(SecretFinding::new(location, FindingKind::Jwt, candidate));
        } else if is_long_key(text, start, end, candidate) {
            findings.insert(SecretFinding::new(location, FindingKind::LongKey, candidate));
        }
    }

    for token in bearer_tokens(text) {
        findings.insert(SecretFinding::new(location, FindingKind::BearerToken, token));
    }

    findings.into_iter().collect()
}

pub fn scan_collection(collection: &Collection) -> Vec<SecretFinding> {
    let redacted = redact_secret_values(collection);
    let Ok(serialized) = serde_json::to_string(&redacted) else {
        return Vec::new();
    };
    scan_text("collection", &serialized)
}

fn candidate_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start: Option<usize> = None;

    for (index, character) in text.char_indices() {
        if is_candidate_char(character) {
            start.get_or_insert(index);
        } else if let Some(begin) = start.take() {
            push_span(&mut spans, begin, index);
        }
    }

    if let Some(begin) = start {
        push_span(&mut spans, begin, text.len());
    }

    spans
}

fn push_span(spans: &mut Vec<(usize, usize)>, start: usize, end: usize) {
    if end.saturating_sub(start) >= MIN_TOKEN_LENGTH {
        spans.push((start, end));
    }
}

fn is_candidate_char(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || matches!(character, '_' | '-' | '.' | '~' | '+' | '/' | '=')
}

fn is_jwt(candidate: &str) -> bool {
    let segments: Vec<&str> = candidate.split('.').collect();
    if segments.len() != 3 {
        return false;
    }
    let Some(header) = segments.first() else {
        return false;
    };
    header.starts_with("eyJ") && segments.iter().all(|segment| is_jwt_segment(segment))
}

fn is_jwt_segment(segment: &str) -> bool {
    segment.len() >= MIN_TOKEN_LENGTH
        && segment
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
}

fn is_long_key(text: &str, start: usize, end: usize, candidate: &str) -> bool {
    candidate.len() >= LONG_KEY_MIN_LENGTH
        && candidate.chars().any(|character| character.is_ascii_alphabetic())
        && candidate.chars().any(|character| character.is_ascii_digit())
        && !candidate.contains("://")
        && !starts_with_http(candidate)
        && !is_placeholder(text, start, end)
        && !follows_url_scheme(text, start)
        && !is_uuid(candidate)
        && !is_relative_url_path(candidate)
        && !follows_placeholder(text, start)
}

fn is_uuid(candidate: &str) -> bool {
    let bytes = candidate.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(index, &byte)| {
        if matches!(index, 8 | 13 | 18 | 23) {
            byte == b'-'
        } else {
            byte.is_ascii_hexdigit()
        }
    })
}

fn is_relative_url_path(candidate: &str) -> bool {
    candidate.starts_with('/') && candidate.bytes().filter(|&byte| byte == b'/').count() >= 2
}

fn follows_placeholder(text: &str, start: usize) -> bool {
    text.get(..start)
        .is_some_and(|prefix| prefix.ends_with("}}"))
}

fn starts_with_http(candidate: &str) -> bool {
    candidate
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http"))
}

fn is_placeholder(text: &str, start: usize, end: usize) -> bool {
    let Some(before) = text.get(..start) else {
        return false;
    };
    let Some(after) = text.get(end..) else {
        return false;
    };
    before
        .trim_end_matches([' ', '\t'])
        .ends_with("{{")
        && after
            .trim_start_matches([' ', '\t'])
            .starts_with("}}")
}

fn follows_url_scheme(text: &str, start: usize) -> bool {
    let window_start = start.saturating_sub(8);
    let Some(prefix) = text.get(window_start..start) else {
        return false;
    };
    let prefix = prefix.to_ascii_lowercase();
    prefix.ends_with("http:") || prefix.ends_with("https:")
}

fn bearer_tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();

    for (index, _) in text.char_indices() {
        if index > 0 {
            let Some(prev) = text.get(..index).and_then(|prefix| prefix.chars().next_back()) else {
                continue;
            };
            if prev.is_ascii_alphanumeric() || prev == '_' {
                continue;
            }
        }
        let Some(rest) = text.get(index..) else {
            continue;
        };
        let Some(keyword) = rest.get(..BEARER_KEYWORD.len()) else {
            continue;
        };
        if !keyword.eq_ignore_ascii_case(BEARER_KEYWORD) {
            continue;
        }
        if let Some(token) = token_after_keyword(text, index + BEARER_KEYWORD.len()) {
            tokens.push(token);
        }
    }

    tokens
}

fn token_after_keyword(text: &str, keyword_end: usize) -> Option<&str> {
    let remainder = text.get(keyword_end..)?;
    let whitespace_length = remainder
        .chars()
        .take_while(|character| matches!(character, ' ' | '\t'))
        .count();
    if whitespace_length == 0 {
        return None;
    }

    let token_start = keyword_end + whitespace_length;
    let token_length = text
        .get(token_start..)?
        .chars()
        .take_while(|character| is_candidate_char(*character))
        .count();
    if token_length < MIN_TOKEN_LENGTH {
        return None;
    }

    text.get(token_start..token_start + token_length)
}

fn preview_of(token: &str) -> String {
    let characters: Vec<char> = token.chars().collect();
    let edge_length = PREVIEW_EDGE_LENGTH.min(characters.len() / 2);
    let head: String = characters.iter().take(edge_length).collect();
    let tail: String = characters
        .iter()
        .skip(characters.len() - edge_length)
        .collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cottonapi_core::{Body, Environment, Item, KeyValue, Method, RawLanguage, Request, Variable};

    const DUMMY_JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJkdW1teSJ9.ZHVtbXktc2lnbmF0dXJl";
    const DUMMY_LONG_KEY: &str = "a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6q7r8s9t0";

    fn kinds(findings: &[SecretFinding]) -> Vec<FindingKind> {
        findings.iter().map(|finding| finding.kind).collect()
    }

    #[test]
    fn detects_jwt_token() {
        let findings = scan_text("header", DUMMY_JWT);

        assert_eq!(kinds(&findings), vec![FindingKind::Jwt]);
        assert_eq!(findings[0].location, "header");
    }

    #[test]
    fn detects_bearer_token() {
        let findings = scan_text("header", "Authorization: Bearer dummy-token-123456");

        assert_eq!(kinds(&findings), vec![FindingKind::BearerToken]);
    }

    #[test]
    fn detects_long_key() {
        let findings = scan_text("body", DUMMY_LONG_KEY);

        assert_eq!(kinds(&findings), vec![FindingKind::LongKey]);
    }

    #[test]
    fn ignores_plain_text_urls_and_placeholders() {
        let text = "Use https://api.example.test/v1/items with {{api_token}} or {{abcdef1234567890abcdef1234567890abcdef12}} for the demo";

        let findings = scan_text("docs", text);

        assert!(findings.is_empty(), "unexpected findings: {findings:?}");
    }

    #[test]
    fn preview_hides_full_token() {
        let findings = scan_text("body", DUMMY_LONG_KEY);
        let finding = findings.first().expect("long key finding");

        assert_eq!(finding.preview.chars().count(), 9);
        assert!(finding.preview.contains('…'));
        assert_ne!(finding.preview, DUMMY_LONG_KEY);
        assert_eq!(finding.preview, "a1b2…s9t0");
    }

    #[test]
    fn scan_text_is_sorted_and_deduplicated() {
        let text = format!("{DUMMY_JWT} Bearer {DUMMY_JWT} {DUMMY_LONG_KEY} {DUMMY_LONG_KEY}");

        let findings = scan_text("body", &text);

        assert_eq!(
            kinds(&findings),
            vec![
                FindingKind::Jwt,
                FindingKind::BearerToken,
                FindingKind::LongKey
            ]
        );
        let unique: BTreeSet<SecretFinding> = findings.iter().cloned().collect();
        assert_eq!(unique.len(), findings.len());
    }

    #[test]
    fn scan_collection_skips_secret_values() {
        let mut collection = Collection::new("Secrets");
        collection.root.variables.push(Variable {
            secret: true,
            ..Variable::new("root_token", DUMMY_JWT)
        });
        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: vec![Variable {
                secret: true,
                ..Variable::new("env_token", DUMMY_JWT)
            }],
        });

        let findings = scan_collection(&collection);

        assert!(findings.is_empty(), "unexpected findings: {findings:?}");
    }

    #[test]
    fn scan_collection_finds_headers_and_body_tokens() {
        let mut collection = Collection::new("Team");
        let mut request = Request::new(
            "Login",
            Method::new("POST"),
            "https://api.example.test/login",
        );
        request.headers.push(KeyValue::new(
            "Authorization",
            "Bearer dummy-bearer-token-123456",
        ));
        request.body = Body::raw(
            RawLanguage::Json,
            format!("{{\"access_token\":\"{DUMMY_JWT}\"}}"),
        );
        collection.root.items.push(Item::Request(Box::new(request)));

        let findings = scan_collection(&collection);
        let kinds: BTreeSet<FindingKind> = findings.iter().map(|finding| finding.kind).collect();

        assert!(kinds.contains(&FindingKind::BearerToken));
        assert!(kinds.contains(&FindingKind::Jwt));
    }

    #[test]
    fn ignores_uuids_and_relative_url_paths() {
        let text = "{\"url\":\"{{base_url}}/api/v1/customers/orders/history\",\"id\":\"550e8400-e29b-41d4-a716-446655440000\"}";

        let findings = scan_text("request", text);

        assert!(findings.is_empty(), "unexpected findings: {findings:?}");
    }

    #[test]
    fn ignores_bearer_inside_longer_word() {
        let findings = scan_text("docs", "cupbearer 1234567890");

        assert!(findings.is_empty(), "unexpected findings: {findings:?}");
    }
}
