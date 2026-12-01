#[derive(Debug, Clone, Copy)]
pub struct CommentSyntax {
    pub backtick_strings: bool,
    pub hash_comments: bool,
}

impl CommentSyntax {
    pub const fn go() -> Self {
        Self {
            backtick_strings: true,
            hash_comments: false,
        }
    }

    pub const fn php() -> Self {
        Self {
            backtick_strings: false,
            hash_comments: true,
        }
    }

    pub const fn javascript() -> Self {
        Self {
            backtick_strings: true,
            hash_comments: false,
        }
    }
}

pub fn strip(source: &str, syntax: CommentSyntax) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut output = String::with_capacity(source.len());
    let mut index = 0;
    let mut quote: Option<char> = None;

    while index < chars.len() {
        let current = chars[index];

        if let Some(active) = quote {
            output.push(current);
            if active != '`' && current == '\\' {
                if let Some(next) = chars.get(index + 1) {
                    output.push(*next);
                    index += 2;
                    continue;
                }
            }
            if current == active {
                quote = None;
            }
            index += 1;
            continue;
        }

        if current == '"' || current == '\'' || (current == '`' && syntax.backtick_strings) {
            quote = Some(current);
            output.push(current);
            index += 1;
            continue;
        }

        if current == '/' && chars.get(index + 1) == Some(&'/') {
            skip_line(&chars, &mut index);
            continue;
        }

        if syntax.hash_comments && current == '#' {
            skip_line(&chars, &mut index);
            continue;
        }

        if current == '/' && chars.get(index + 1) == Some(&'*') {
            index += 2;
            while index < chars.len() {
                if chars[index] == '*' && chars.get(index + 1) == Some(&'/') {
                    index += 2;
                    break;
                }
                if chars[index] == '\n' {
                    output.push('\n');
                }
                index += 1;
            }
            continue;
        }

        output.push(current);
        index += 1;
    }

    output
}

fn skip_line(chars: &[char], index: &mut usize) {
    while *index < chars.len() && chars[*index] != '\n' {
        *index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{strip, CommentSyntax};

    #[test]
    fn removes_comments_but_keeps_strings_and_lines() {
        let source =
            "Route::get('a/{id}', h); // Route::get('fake')\n/* block */\nRoute::post('b', h);";
        let stripped = strip(source, CommentSyntax::php());
        assert!(stripped.contains("Route::get('a/{id}', h);"));
        assert!(!stripped.contains("fake"));
        assert!(stripped.contains("Route::post('b', h);"));
        assert_eq!(stripped.lines().count(), source.lines().count());
    }

    #[test]
    fn keeps_slashes_inside_strings() {
        let source = "url := \"http://example.com/a\" // comment";
        let stripped = strip(source, CommentSyntax::go());
        assert!(stripped.contains("http://example.com/a"));
        assert!(!stripped.contains("comment"));
    }
}
