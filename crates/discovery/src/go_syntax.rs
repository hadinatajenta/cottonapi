use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct GoSource {
    pub relative: String,
    pub dir: PathBuf,
    pub raw: String,
    pub stripped: String,
}

#[derive(Debug, Clone)]
pub struct Call {
    pub receiver: String,
    pub name: String,
    pub args: Vec<String>,
    pub start: usize,
    pub end: usize,
}

pub fn find_calls(source: &str) -> Vec<Call> {
    let bytes = source.as_bytes();
    let mut calls = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'"' | b'\'' | b'`' => {
                index = skip_string(source, index);
            }
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                index = skip_line_comment(source, index);
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = skip_block_comment(source, index);
            }
            b'.' => {
                let name_start = index + 1;
                let mut name_end = name_start;
                while name_end < bytes.len()
                    && (bytes[name_end].is_ascii_alphanumeric() || bytes[name_end] == b'_')
                {
                    name_end += 1;
                }
                if name_end == name_start {
                    index += 1;
                    continue;
                }

                let mut open = name_end;
                while open < bytes.len() && bytes[open].is_ascii_whitespace() {
                    open += 1;
                }
                if bytes.get(open) != Some(&b'(') {
                    index = name_end;
                    continue;
                }
                let Some(close) = matching_delimiter(source, open) else {
                    break;
                };
                let args = split_top_level(&source[open + 1..close], ',')
                    .into_iter()
                    .map(|value| value.trim().to_string())
                    .collect();
                calls.push(Call {
                    receiver: receiver_before(source, index),
                    name: source[name_start..name_end].to_string(),
                    args,
                    start: index,
                    end: close + 1,
                });
                index = close + 1;
            }
            _ => index += 1,
        }
    }

    calls
}

pub fn matching_delimiter(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let opener = *bytes.get(open)?;
    let closer = match opener {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        _ => return None,
    };
    let mut depth = 0usize;
    let mut index = open;

    while index < bytes.len() {
        match bytes[index] {
            b'"' | b'\'' | b'`' => {
                index = skip_string(source, index);
                continue;
            }
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                index = skip_line_comment(source, index);
                continue;
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = skip_block_comment(source, index);
                continue;
            }
            byte if byte == opener => depth += 1,
            byte if byte == closer => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

pub fn split_top_level(source: &str, separator: char) -> Vec<String> {
    let bytes = source.as_bytes();
    let separator = separator as u8;
    let mut parts = Vec::new();
    let mut start = 0;
    let mut index = 0;
    let mut depth = 0usize;

    while index < bytes.len() {
        match bytes[index] {
            b'"' | b'\'' | b'`' => {
                index = skip_string(source, index);
                continue;
            }
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                index = skip_line_comment(source, index);
                continue;
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = skip_block_comment(source, index);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            byte if byte == separator && depth == 0 => {
                parts.push(source[start..index].to_string());
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    parts.push(source[start..].to_string());
    parts
}

pub fn receiver_before(source: &str, position: usize) -> String {
    let bytes = source.as_bytes();
    let mut end = position;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    source[start..end].to_string()
}

pub fn assignment_target(source: &str, position: usize) -> Option<String> {
    let prefix = &source[..position];
    let start = prefix
        .rfind(['\n', ';', '{', '}'])
        .map(|index| index + 1)
        .unwrap_or(0);
    let segment = prefix[start..].trim();
    let assignment = segment
        .rfind(":=")
        .map(|index| (index, 2))
        .or_else(|| {
            segment
                .rfind('=')
                .filter(|index| {
                    !segment[..*index].ends_with(['=', '!', '<', '>'])
                })
                .map(|index| (index, 1))
        })?;
    let left = segment[..assignment.0].trim();
    let name = left.split_whitespace().last()?;
    let cleaned: String = name
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || *character == '_')
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

fn skip_string(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let quote = bytes.get(start).copied().unwrap_or(b'"');
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b'\\' && quote != b'`' {
            index += 2;
            continue;
        }
        if bytes[index] == quote {
            return index + 1;
        }
        index += 1;
    }
    bytes.len()
}

fn skip_line_comment(source: &str, start: usize) -> usize {
    source[start..]
        .find('\n')
        .map(|offset| start + offset + 1)
        .unwrap_or(source.len())
}

fn skip_block_comment(source: &str, start: usize) -> usize {
    source[start..]
        .find("*/")
        .map(|offset| start + offset + 2)
        .unwrap_or(source.len())
}
