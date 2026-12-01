use cottonapi_core::ImportError;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct RawBlock {
    pub name: String,
    pub body: String,
    pub is_list: bool,
    pub line: usize,
}

pub fn split_blocks(input: &str, path: Option<&Path>) -> Result<Vec<RawBlock>, ImportError> {
    let lines: Vec<&str> = input
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .collect();
    let mut blocks = Vec::new();
    let mut index = 0;

    while index < lines.len() {
        let trimmed = lines[index].trim();
        if trimmed.is_empty() {
            index += 1;
            continue;
        }

        let (name, is_list) = parse_header(trimmed).ok_or_else(|| {
            ImportError::parse(path, Some(index + 1), format!("unexpected line: {trimmed}"))
        })?;

        let block_line = index + 1;
        index += 1;
        let content_start = index;

        while index < lines.len() && !closes_block(&lines, index, is_list) {
            index += 1;
        }

        if index >= lines.len() {
            return Err(ImportError::parse(
                path,
                Some(block_line),
                format!("unterminated block `{name}`"),
            ));
        }

        let body = outdent(&lines[content_start..index].join("\n"));
        blocks.push(RawBlock {
            name,
            body,
            is_list,
            line: block_line,
        });
        index += 1;
    }

    Ok(blocks)
}

fn parse_header(line: &str) -> Option<(String, bool)> {
    if let Some(rest) = line.strip_suffix('{') {
        let name = rest.trim();
        if !name.is_empty() {
            return Some((name.to_string(), false));
        }
    }
    if let Some(rest) = line.strip_suffix('[') {
        let name = rest.trim();
        if !name.is_empty() {
            return Some((name.to_string(), true));
        }
    }
    None
}

fn closes_block(lines: &[&str], index: usize, is_list: bool) -> bool {
    let line = lines[index];
    if is_list {
        return line.trim() == "]";
    }
    if !line.starts_with('}') {
        return false;
    }
    match lines[index + 1..]
        .iter()
        .find(|next| !next.trim().is_empty())
    {
        None => true,
        Some(next) => parse_header(next.trim()).is_some(),
    }
}

pub fn outdent(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);

    let dedented: Vec<&str> = lines
        .iter()
        .map(|line| {
            if line.len() >= indent {
                &line[indent..]
            } else {
                line.trim_start()
            }
        })
        .collect();

    dedented.join("\n").trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::{outdent, split_blocks};

    #[test]
    fn splits_dictionary_and_text_blocks() {
        let input =
            "meta {\n  name: Demo\n  type: http\n}\n\nbody:json {\n  {\n    \"a\": 1\n  }\n}\n";
        let blocks = split_blocks(input, None).expect("parse");
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].name, "meta");
        assert_eq!(blocks[0].body, "name: Demo\ntype: http");
        assert_eq!(blocks[1].body, "{\n  \"a\": 1\n}");
    }

    #[test]
    fn keeps_braces_inside_text_blocks() {
        let input = "body:json {\n  {\n    \"a\": {\n      \"b\": 1\n    }\n  }\n}\n";
        let blocks = split_blocks(input, None).expect("parse");
        assert!(blocks[0].body.ends_with('}'));
        assert_eq!(blocks[0].body.matches('}').count(), 2);
    }

    #[test]
    fn parses_list_blocks() {
        let input = "meta {\n  tags: [\n    a\n    b\n  ]\n}\n";
        let blocks = split_blocks(input, None).expect("parse");
        assert_eq!(blocks[0].body, "tags: [\n  a\n  b\n]");
    }

    #[test]
    fn rejects_unterminated_block() {
        let error = split_blocks("meta {\n  name: x\n", None).expect_err("must fail");
        assert!(error.to_string().contains("unterminated block"));
    }

    #[test]
    fn rejects_stray_content() {
        let error = split_blocks("not a block\n", None).expect_err("must fail");
        assert!(error.to_string().contains("line 1"));
    }

    #[test]
    fn keeps_column_zero_braces_inside_text_blocks() {
        let input = "body:json {\n{\n  \"a\": [\n    1\n  ]\n}\n}\n\nmeta {\n  name: x\n}\n";
        let blocks = split_blocks(input, None).expect("parse");
        assert_eq!(blocks.len(), 2);
        assert!(blocks[0].body.ends_with('}'));
        assert_eq!(blocks[0].body.matches('}').count(), 1);
    }

    #[test]
    fn outdents_shared_indent_only() {
        assert_eq!(outdent("  a\n    b\n  c"), "a\n  b\nc");
    }
}
