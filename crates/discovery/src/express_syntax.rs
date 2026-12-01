use crate::util::{read_string_literal, strip_dot_segments};
use std::path::{Path, PathBuf};

pub fn split_top_level(expression: &str) -> Vec<String> {
    let chars: Vec<char> = expression.chars().collect();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0i32;
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '\'' | '"' | '`' => {
                if let Some((_, end)) = read_string_literal(&chars, index) {
                    index = end;
                    continue;
                }
            }
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(
                    chars[start..index]
                        .iter()
                        .collect::<String>()
                        .trim()
                        .to_string(),
                );
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    let tail = chars[start.min(chars.len())..].iter().collect::<String>();
    if !tail.trim().is_empty() {
        parts.push(tail.trim().to_string());
    }
    parts
}

pub fn first_argument(expression: &str) -> String {
    split_top_level(expression)
        .into_iter()
        .next()
        .unwrap_or_default()
}

pub fn matching(chars: &[char], open: usize, left: char, right: char) -> Option<usize> {
    let mut depth = 0i32;
    let mut index = open;
    while index < chars.len() {
        let current = chars[index];
        if current == left {
            depth += 1;
        } else if current == right {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

pub fn receiver_before(chars: &[char], dot: usize) -> String {
    let mut end = dot;
    while end > 0 && chars[end - 1].is_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && (chars[start - 1].is_ascii_alphanumeric() || chars[start - 1] == '_') {
        start -= 1;
    }
    chars[start..end].iter().collect()
}

pub fn read_word(chars: &[char], from: usize) -> (String, usize) {
    let mut cursor = from;
    while cursor < chars.len() && (chars[cursor].is_ascii_alphanumeric() || chars[cursor] == '_') {
        cursor += 1;
    }
    (chars[from..cursor].iter().collect(), cursor)
}

pub fn skip_space(chars: &[char], from: usize) -> Option<usize> {
    let mut cursor = from;
    while cursor < chars.len() {
        if !chars[cursor].is_whitespace() {
            return Some(cursor);
        }
        cursor += 1;
    }
    None
}

pub fn is_identifier(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with(|character: char| character.is_ascii_digit())
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub fn normalize(path: &Path) -> PathBuf {
    PathBuf::from(strip_dot_segments(&path.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::{first_argument, is_identifier, split_top_level};

    #[test]
    fn splits_arguments_at_top_level_commas() {
        let parts = split_top_level("'/x', verify, handler({ a: 1, b: 2 })");
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], "'/x'");
        assert_eq!(first_argument("'/x', handler)"), "'/x'");
    }

    #[test]
    fn validates_javascript_identifiers() {
        assert!(is_identifier("usersRouter"));
        assert!(!is_identifier("1abc"));
        assert!(!is_identifier("a.b"));
    }
}
