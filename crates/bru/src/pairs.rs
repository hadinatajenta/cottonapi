#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pair {
    pub name: String,
    pub value: String,
    pub enabled: bool,
    pub expression: bool,
    pub description: Option<String>,
    pub content_type: Option<String>,
    pub list: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default)]
struct Annotations {
    description: Option<String>,
    content_type: Option<String>,
}

pub fn parse_pairs(body: &str) -> Vec<Pair> {
    let lines: Vec<&str> = body.lines().collect();
    let mut pairs = Vec::new();
    let mut pending = Annotations::default();
    let mut index = 0;

    while index < lines.len() {
        let trimmed = lines[index].trim();
        if trimmed.is_empty() {
            index += 1;
            continue;
        }

        if is_annotation(trimmed) {
            let (annotations, consumed) = read_annotation(&lines, index);
            merge_annotations(&mut pending, annotations);
            index += consumed;
            continue;
        }

        let (mut pair, consumed) = read_pair(&lines, index, &pending);
        let description = pending.description.take();
        let content_type = pending.content_type.take();
        pending = Annotations::default();
        if pair.name.is_empty() {
            index += consumed.max(1);
            continue;
        }
        if pair.description.is_none() {
            pair.description = description;
        }
        if pair.content_type.is_none() {
            pair.content_type = content_type;
        }
        pairs.push(pair);
        index += consumed.max(1);
    }

    pairs
}

fn merge_annotations(target: &mut Annotations, source: Annotations) {
    if source.description.is_some() {
        target.description = source.description;
    }
    if source.content_type.is_some() {
        target.content_type = source.content_type;
    }
}

fn is_annotation(line: &str) -> bool {
    line.starts_with('@') && line.contains('(')
}

fn read_annotation(lines: &[&str], start: usize) -> (Annotations, usize) {
    let mut annotations = Annotations::default();
    let first = lines[start].trim();
    let (name, arguments) = split_annotation(first);
    let mut consumed = 1;

    let arguments = if arguments.contains("'''") && arguments.matches("'''").count() < 2 {
        let mut buffer = arguments.to_string();
        while start + consumed < lines.len() {
            let next = lines[start + consumed].trim();
            buffer.push('\n');
            buffer.push_str(next);
            consumed += 1;
            if next.contains("'''") {
                break;
            }
        }
        buffer
    } else {
        arguments.to_string()
    };

    let value = clean_annotation_value(&arguments);
    match name.as_str() {
        "description" | "name" => annotations.description = Some(value),
        "contentType" => annotations.content_type = Some(value),
        _ => {}
    }

    (annotations, consumed)
}

fn split_annotation(line: &str) -> (String, &str) {
    let name = line
        .trim_start_matches('@')
        .split_once('(')
        .map(|(name, _)| name.trim().to_string())
        .unwrap_or_default();
    let arguments = line
        .split_once('(')
        .map(|(_, rest)| rest.trim_end().trim_end_matches(')'))
        .unwrap_or("");
    (name, arguments)
}

fn clean_annotation_value(arguments: &str) -> String {
    let trimmed = arguments.trim();
    if let Some(rest) = trimmed.strip_prefix("'''") {
        return rest.trim_end_matches("'''").trim().to_string();
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        return rest.trim_end_matches('"').replace("\\\"", "\"");
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        return rest.trim_end_matches('\'').to_string();
    }
    trimmed.to_string()
}

fn read_pair(lines: &[&str], start: usize, annotations: &Annotations) -> (Pair, usize) {
    let mut line = lines[start].trim();
    let mut enabled = true;
    let mut expression = false;

    if let Some(rest) = line.strip_prefix('~') {
        enabled = false;
        line = rest.trim_start();
    }

    if let Some(rest) = line.strip_prefix('@') {
        expression = true;
        line = rest.trim_start();
    }

    let (name, raw_value) = match split_key_value(line) {
        Some(parts) => parts,
        None => return (Pair::default(), 1),
    };

    let mut pair = Pair {
        name,
        value: raw_value.trim().to_string(),
        enabled,
        expression,
        description: annotations.description.clone(),
        content_type: annotations.content_type.clone(),
        list: None,
    };

    if let Some(value) = pair.value.clone().strip_prefix("'''") {
        let (text, consumed) = read_text_block(lines, start, value, &mut pair);
        pair.value = text;
        return (pair, consumed);
    }

    if pair.value.ends_with('[') {
        let (items, consumed) = read_list_block(lines, start);
        pair.value = String::new();
        pair.list = Some(items);
        return (pair, consumed);
    }

    (pair, 1)
}

fn split_key_value(line: &str) -> Option<(String, String)> {
    if let Some(rest) = line.strip_prefix('"') {
        let mut name = String::new();
        let mut escaped = false;
        let mut end = None;
        for (offset, character) in rest.char_indices() {
            if escaped {
                name.push(character);
                escaped = false;
                continue;
            }
            match character {
                '\\' => escaped = true,
                '"' => {
                    end = Some(offset + 1);
                    break;
                }
                _ => name.push(character),
            }
        }
        let end = end?;
        let remainder = rest[end..].trim_start().strip_prefix(':')?;
        return Some((name, remainder.trim().to_string()));
    }

    let (name, value) = line.split_once(':')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some((name.to_string(), value.trim().to_string()))
}

fn read_text_block(lines: &[&str], start: usize, first: &str, pair: &mut Pair) -> (String, usize) {
    let mut buffer = String::new();
    let mut consumed = 1;
    let mut remainder = first;

    loop {
        if let Some(closing) = remainder.find("'''") {
            buffer.push_str(&remainder[..closing]);
            let trailing = remainder[closing + 3..].trim();
            if let Some(arguments) = trailing.strip_prefix("@contentType(") {
                pair.content_type = Some(arguments.trim_end_matches(')').trim().to_string());
            }
            break;
        }

        if !buffer.is_empty() {
            buffer.push('\n');
        }
        buffer.push_str(remainder);

        if start + consumed >= lines.len() {
            break;
        }
        remainder = lines[start + consumed];
        consumed += 1;
    }

    (crate::lexer::outdent(&buffer), consumed)
}

fn read_list_block(lines: &[&str], start: usize) -> (Vec<String>, usize) {
    let mut items = Vec::new();
    let mut consumed = 1;

    while start + consumed < lines.len() {
        let candidate = lines[start + consumed].trim();
        consumed += 1;
        if candidate == "]" {
            break;
        }
        if candidate.is_empty() {
            continue;
        }
        items.push(candidate.trim_end_matches(',').to_string());
    }

    (items, consumed)
}

#[cfg(test)]
#[path = "pairs_tests.rs"]
mod tests;

pub(crate) fn value_of(pairs: &[Pair], name: &str) -> Option<String> {
    pairs
        .iter()
        .find(|pair| pair.name == name && pair.enabled)
        .map(|pair| pair.value.clone())
        .filter(|value| !value.is_empty())
}
