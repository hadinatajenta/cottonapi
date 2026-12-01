use crate::util::read_string_literal;

pub fn group_prefix(chars: &[char], group_index: usize, open: usize) -> String {
    let forward_end = (open + 400).min(chars.len());
    if let Some(prefix) = find_prefix_assignment(&chars[open..forward_end]) {
        return prefix;
    }
    let boundary = (0..group_index)
        .rev()
        .find(|position| matches!(chars[*position], ';' | '{' | '}'))
        .map(|position| position + 1)
        .unwrap_or(group_index.saturating_sub(300));
    find_prefix_call(&chars[boundary..group_index]).unwrap_or_default()
}

pub fn match_declaration(chars: &[char], open: usize) -> Option<(Vec<String>, String)> {
    let mut cursor = skip_whitespace(chars, open + 1);
    if chars.get(cursor) != Some(&'[') {
        return None;
    }
    cursor += 1;
    let mut methods = Vec::new();
    while cursor < chars.len() {
        cursor = skip_whitespace(chars, cursor);
        match chars.get(cursor) {
            Some('\'') | Some('"') => {
                let (value, end) = read_string_literal(chars, cursor)?;
                methods.push(value);
                cursor = end;
            }
            Some(']') => {
                cursor += 1;
                break;
            }
            Some(',') => cursor += 1,
            _ => return None,
        }
    }
    let mut cursor = skip_whitespace(chars, cursor);
    if chars.get(cursor) == Some(&',') {
        cursor = skip_whitespace(chars, cursor + 1);
    }
    let (route_path, _) = read_string_literal(chars, cursor)?;
    Some((methods, route_path))
}

pub fn read_word(chars: &[char], from: usize) -> (String, usize) {
    let mut cursor = from;
    while cursor < chars.len() && (chars[cursor].is_ascii_alphanumeric() || chars[cursor] == '_') {
        cursor += 1;
    }
    (chars[from..cursor].iter().collect(), cursor)
}

pub fn skip_whitespace(chars: &[char], from: usize) -> usize {
    let mut cursor = from;
    while cursor < chars.len() && chars[cursor].is_whitespace() {
        cursor += 1;
    }
    cursor
}

fn find_prefix_assignment(chars: &[char]) -> Option<String> {
    let text: String = chars.iter().collect();
    let mut search_from = 0;
    while let Some(found) = text[search_from..].find("prefix") {
        let position = search_from + found;
        let after = position + "prefix".len();
        let mut cursor = skip_whitespace(chars, after);
        if matches!(chars.get(cursor), Some('\'') | Some('"')) {
            cursor += 1;
        }
        cursor = skip_whitespace(chars, cursor);
        if chars.get(cursor) != Some(&'=') {
            search_from = after;
            continue;
        }
        let cursor = skip_whitespace(chars, cursor + 1);
        if chars.get(cursor) == Some(&'>') {
            let cursor = skip_whitespace(chars, cursor + 1);
            if let Some((value, _)) = read_string_literal(chars, cursor) {
                return Some(value);
            }
        }
        search_from = after;
    }
    None
}

fn find_prefix_call(chars: &[char]) -> Option<String> {
    let text: String = chars.iter().collect();
    let position = text.rfind("prefix")?;
    let after = position + "prefix".len();
    let open = skip_whitespace(chars, after);
    if chars.get(open) != Some(&'(') {
        return None;
    }
    let cursor = skip_whitespace(chars, open + 1);
    read_string_literal(chars, cursor).map(|(value, _)| value)
}

#[cfg(test)]
mod tests {
    use super::group_prefix;

    #[test]
    fn reads_laravel_prefix_call() {
        let source: Vec<char> = "Route::prefix('v1')->group(function () {".chars().collect();
        let group_index = source
            .windows(7)
            .position(|window| window == ['-', '>', 'g', 'r', 'o', 'u', 'p'])
            .expect("group");
        let open = source[group_index..]
            .iter()
            .position(|value| *value == '(')
            .expect("open")
            + group_index;
        assert_eq!(group_prefix(&source, group_index, open), "v1");
    }

    #[test]
    fn reads_lumen_prefix_assignment() {
        let source: Vec<char> = "->group(['prefix' => 'mms/v1'], function () {"
            .chars()
            .collect();
        let group_index = 0;
        let open = source.iter().position(|value| *value == '(').expect("open");
        assert_eq!(group_prefix(&source, group_index, open), "mms/v1");
    }
}
