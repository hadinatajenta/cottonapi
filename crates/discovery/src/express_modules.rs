use crate::comments::{strip, CommentSyntax};
use crate::express_syntax::{is_identifier, matching, normalize, split_top_level};
use crate::util::{literal_in_expression, read_string_literal};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn resolve_spec(base: &Path, spec: &str) -> Option<PathBuf> {
    if !spec.starts_with('.') {
        return None;
    }
    let joined = normalize(&base.join(spec));
    let mut candidates = vec![joined.clone()];
    if joined.extension().is_none() {
        for extension in ["js", "cjs", "mjs"] {
            candidates.push(joined.with_extension(extension));
        }
    }
    if joined.is_dir() {
        for name in ["index.js", "index.cjs", "index.mjs"] {
            candidates.push(joined.join(name));
        }
    }
    candidates.into_iter().find(|candidate| candidate.is_file())
}

pub fn module_exports(path: &Path) -> BTreeMap<String, String> {
    let Ok(source) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let stripped = strip(&source, CommentSyntax::javascript());
    let bindings = parse_bindings(&stripped);
    parse_exports(&stripped, &bindings)
}

pub fn parse_bindings(source: &str) -> BTreeMap<String, String> {
    let mut bindings = BTreeMap::new();
    let mut cursor = 0;
    while let Some(found) = source[cursor..].find("require(") {
        let position = cursor + found;
        let after = position + "require(".len();
        let chars: Vec<char> = source[after..].chars().collect();
        let whitespace = chars
            .iter()
            .take_while(|value| value.is_whitespace())
            .count();
        if let Some((spec, _)) = read_string_literal(&chars, whitespace) {
            if let Some(equal) = source[..position].rfind('=') {
                let left = source[..equal].trim_end();
                let name = left
                    .rsplit(char::is_whitespace)
                    .next()
                    .unwrap_or_default()
                    .trim();
                if is_identifier(name) && name != "require" {
                    bindings.insert(name.to_string(), spec);
                }
            }
        }
        cursor = after;
    }

    for line in source.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("import ") else {
            continue;
        };
        let Some(from) = rest.find(" from ") else {
            continue;
        };
        let name = rest[..from].trim();
        if !is_identifier(name) {
            continue;
        }
        if let Some(spec) = literal_in_expression(&rest[from + " from ".len()..]) {
            bindings.insert(name.to_string(), spec);
        }
    }
    bindings
}

fn parse_exports(source: &str, bindings: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut exports = BTreeMap::new();
    let Some(position) = source.find("module.exports") else {
        return exports;
    };
    let Some(equal) = source[position..].find('=') else {
        return exports;
    };
    let body = &source[position + equal + 1..];
    let Some(open) = body.find('{') else {
        return exports;
    };
    let chars: Vec<char> = body[open..].chars().collect();
    let Some(close) = matching(&chars, 0, '{', '}') else {
        return exports;
    };
    let block: String = chars[1..close].iter().collect();
    for entry in split_top_level(&block) {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        let (name, value) = match entry.split_once(':') {
            Some((name, value)) => (name.trim(), value.trim()),
            None => (entry, entry),
        };
        let resolved = bindings
            .get(value)
            .cloned()
            .or_else(|| literal_in_expression(value));
        if let Some(spec) = resolved {
            if is_identifier(name) {
                exports.insert(name.to_string(), spec);
            }
        }
    }
    exports
}

#[cfg(test)]
mod tests {
    use super::{parse_bindings, parse_exports};
    use std::collections::BTreeMap;

    #[test]
    fn reads_require_bindings() {
        let source =
            "const express = require('express');\nconst users = require('./routes/users');";
        let bindings = parse_bindings(source);
        assert_eq!(bindings.get("express"), Some(&"express".to_string()));
        assert_eq!(bindings.get("users"), Some(&"./routes/users".to_string()));
    }

    #[test]
    fn reads_object_exports_through_bindings() {
        let source = "const micro = require('./micro');\nmodule.exports = { micro };";
        let bindings = parse_bindings(source);
        let exports = parse_exports(source, &bindings);
        assert_eq!(exports.get("micro"), Some(&"./micro".to_string()));
        assert_eq!(
            parse_exports("module.exports = router;", &BTreeMap::new()).len(),
            0
        );
    }
}
