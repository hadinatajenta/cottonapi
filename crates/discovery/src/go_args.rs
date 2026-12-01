use crate::util::read_string_literal;

const METHOD_NAMES: &[&str] = &[
    "GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "HEAD", "Get", "Post", "Put", "Patch",
    "Delete", "Options", "Head",
];

pub fn method_chain(remaining: &str, path_expression: &str) -> Option<Vec<String>> {
    let offset = remaining.find(path_expression)? + path_expression.len();
    let tail = &remaining[offset..];
    let methods_index = tail.find(".Methods(")? + ".Methods(".len();
    let body = &tail[methods_index..];
    let expression = first_argument(body);
    let chars: Vec<char> = expression.chars().collect();
    let mut methods = Vec::new();
    let mut cursor = 0;
    while cursor < chars.len() {
        if matches!(chars[cursor], '"' | '`') {
            if let Some((value, end)) = read_string_literal(&chars, cursor) {
                if METHOD_NAMES
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(&value))
                {
                    methods.push(value.to_ascii_uppercase());
                }
                cursor = end;
                continue;
            }
        }
        cursor += 1;
    }
    (!methods.is_empty()).then_some(methods)
}

pub fn first_argument(expression: &str) -> String {
    let chars: Vec<char> = expression.chars().collect();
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
            ')' | ']' | '}' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            ',' if depth == 0 => break,
            _ => {}
        }
        index += 1;
    }
    chars[..index].iter().collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::first_argument;

    #[test]
    fn extracts_first_argument_until_top_level_comma() {
        assert_eq!(first_argument(" \"/x\", handler)"), "\"/x\"");
        assert_eq!(first_argument(" pattern, func(w, r) {}"), "pattern");
    }
}
