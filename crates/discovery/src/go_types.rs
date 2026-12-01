use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Map, Value};

use crate::go_syntax::{matching_delimiter, GoSource};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    String,
    Number,
    Bool,
    Object(String),
    Array(Box<FieldKind>),
    Any,
}

#[derive(Debug, Clone)]
pub struct FieldDef {
    pub name: String,
    pub json_name: Option<String>,
    pub form_name: Option<String>,
    pub uri_name: Option<String>,
    pub kind: FieldKind,
    pub required: bool,
    pub example: Option<String>,
    pub embedded: bool,
    pub skip_json: bool,
}

#[derive(Debug, Clone)]
pub struct StructDef {
    pub name: String,
    pub dir: std::path::PathBuf,
    pub fields: Vec<FieldDef>,
}

#[derive(Debug, Clone)]
pub struct FunctionDef {
    pub dir: std::path::PathBuf,
    pub body: String,
}

#[derive(Debug, Clone, Default)]
pub struct TypeIndex {
    structs: BTreeMap<String, Vec<StructDef>>,
    functions: BTreeMap<String, Vec<FunctionDef>>,
}

impl TypeIndex {
    pub fn build(sources: &[GoSource]) -> Self {
        let mut index = TypeIndex::default();
        for source in sources {
            for (name, body) in find_structs(&source.stripped) {
                index
                    .structs
                    .entry(name.clone())
                    .or_default()
                    .push(StructDef {
                        name,
                        dir: source.dir.clone(),
                        fields: parse_fields(&body),
                    });
            }
            for (name, body) in find_functions(&source.stripped) {
                index
                    .functions
                    .entry(name.clone())
                    .or_default()
                    .push(FunctionDef {
                        dir: source.dir.clone(),
                        body,
                    });
            }
        }
        index
    }

    pub fn json_skeleton(&self, expression: &str, dir: &Path) -> Option<Value> {
        let expression = expression.trim();
        let expression = expression.trim_start_matches('&').trim();
        if let Some(inner) = expression.strip_prefix("[]") {
            return Some(Value::Array(
                self.json_skeleton(inner, dir).into_iter().collect(),
            ));
        }
        let name = type_name(expression);
        let definition = self.resolve_struct(&name, dir)?;
        let mut seen = BTreeSet::new();
        seen.insert(definition.name.clone());
        self.struct_value(definition, &mut seen, 0)
    }

    pub fn form_fields(&self, expression: &str, dir: &Path) -> Vec<FieldDef> {
        let name = type_name(expression.trim_start_matches('&'));
        let Some(definition) = self.resolve_struct(&name, dir) else {
            return Vec::new();
        };
        definition
            .fields
            .iter()
            .filter(|field| !field.embedded)
            .cloned()
            .collect()
    }

    pub fn function(&self, name: &str, dir: &Path) -> Option<&FunctionDef> {
        let candidates = self.functions.get(name)?;
        candidates
            .iter()
            .find(|function| function.dir == dir)
            .or_else(|| candidates.first())
    }

    fn resolve_struct(&self, name: &str, dir: &Path) -> Option<&StructDef> {
        let candidates = self.structs.get(name)?;
        candidates
            .iter()
            .find(|structure| structure.dir == dir)
            .or_else(|| (candidates.len() == 1).then(|| &candidates[0]))
    }

    fn struct_value(
        &self,
        definition: &StructDef,
        seen: &mut BTreeSet<String>,
        depth: usize,
    ) -> Option<Value> {
        if depth > 8 {
            return Some(Value::Object(Map::new()));
        }
        let mut object = Map::new();
        for field in &definition.fields {
            if field.embedded {
                let FieldKind::Object(name) = &field.kind else {
                    continue;
                };
                if !seen.insert(name.clone()) {
                    continue;
                }
                if let Some(nested) = self.resolve_struct(name, &definition.dir) {
                    if let Some(Value::Object(nested)) =
                        self.struct_value(nested, seen, depth + 1)
                    {
                        object.extend(nested);
                    }
                }
                seen.remove(name);
                continue;
            }
            if field.skip_json {
                continue;
            }
            let key = field
                .json_name
                .clone()
                .unwrap_or_else(|| field.name.clone());
            let value = self.field_value(&field.kind, &definition.dir, seen, depth + 1);
            object.insert(key, value);
        }
        Some(Value::Object(object))
    }

    fn field_value(
        &self,
        kind: &FieldKind,
        dir: &Path,
        seen: &mut BTreeSet<String>,
        depth: usize,
    ) -> Value {
        match kind {
            FieldKind::String => Value::String(String::new()),
            FieldKind::Number => Value::Number(0.into()),
            FieldKind::Bool => Value::Bool(false),
            FieldKind::Any => Value::Object(Map::new()),
            FieldKind::Array(inner) => match inner.as_ref() {
                FieldKind::Object(name) => {
                    if !seen.insert(name.clone()) {
                        return Value::Array(Vec::new());
                    }
                    let value = self
                        .resolve_struct(name, dir)
                        .and_then(|definition| self.struct_value(definition, seen, depth + 1))
                        .unwrap_or_else(|| Value::Object(Map::new()));
                    seen.remove(name);
                    Value::Array(vec![value])
                }
                _ => Value::Array(Vec::new()),
            },
            FieldKind::Object(name) => {
                if !seen.insert(name.clone()) {
                    return Value::Object(Map::new());
                }
                let value = self
                    .resolve_struct(name, dir)
                    .and_then(|definition| self.struct_value(definition, seen, depth + 1))
                    .unwrap_or_else(|| Value::Object(Map::new()));
                seen.remove(name);
                value
            }
        }
    }
}

pub fn type_name(expression: &str) -> String {
    let trimmed = expression
        .trim()
        .trim_start_matches('&')
        .trim_start_matches('*')
        .trim();
    let without_body = match trimmed.find('{') {
        Some(index) => trimmed[..index].trim(),
        None => trimmed,
    };
    without_body
        .rsplit('.')
        .next()
        .unwrap_or(without_body)
        .to_string()
}

fn find_structs(source: &str) -> Vec<(String, String)> {
    let mut structures = Vec::new();
    let mut index = 0;
    while let Some(found) = source[index..].find("type ") {
        let start = index + found;
        let previous_is_word = source[..start]
            .chars()
            .last()
            .is_some_and(|character| character.is_ascii_alphanumeric() || character == '_');
        if previous_is_word {
            index = start + 5;
            continue;
        }
        let name_start = start + 5;
        let name = source[name_start..]
            .chars()
            .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
            .collect::<String>();
        if name.is_empty() {
            index = name_start;
            continue;
        }
        let after_name = name_start + name.len();
        let mut cursor = after_name;
        while source
            .as_bytes()
            .get(cursor)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            cursor += 1;
        }
        if !source[cursor..].starts_with("struct") {
            index = after_name;
            continue;
        }
        let after_struct = cursor + "struct".len();
        let mut open = after_struct;
        while source
            .as_bytes()
            .get(open)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            open += 1;
        }
        if source.as_bytes().get(open) != Some(&b'{') {
            index = after_struct;
            continue;
        }
        let Some(close) = matching_delimiter(source, open) else {
            break;
        };
        structures.push((name, source[open + 1..close].to_string()));
        index = close + 1;
    }
    structures
}

fn find_functions(source: &str) -> Vec<(String, String)> {
    let mut functions = Vec::new();
    let mut index = 0;
    while let Some(found) = source[index..].find("func ") {
        let start = index + found;
        let previous_is_word = source[..start]
            .chars()
            .last()
            .is_some_and(|character| character.is_ascii_alphanumeric() || character == '_');
        if previous_is_word {
            index = start + 5;
            continue;
        }
        let mut cursor = start + "func ".len();
        while source
            .as_bytes()
            .get(cursor)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            cursor += 1;
        }
        if source.as_bytes().get(cursor) == Some(&b'(') {
            let Some(close) = matching_delimiter(source, cursor) else {
                break;
            };
            cursor = close + 1;
            while source
                .as_bytes()
                .get(cursor)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                cursor += 1;
            }
        }
        let name: String = source[cursor..]
            .chars()
            .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
            .collect();
        if name.is_empty() {
            index = cursor;
            continue;
        }
        cursor += name.len();
        let Some(open) = find_body_open(source, cursor) else {
            index = cursor;
            continue;
        };
        let Some(close) = matching_delimiter(source, open) else {
            break;
        };
        functions.push((name, source[open + 1..close].to_string()));
        index = close + 1;
    }
    functions
}

fn find_body_open(source: &str, from: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = from;
    let mut depth = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            b'{' if depth == 0 => return Some(index),
            b';' => return None,
            _ => {}
        }
        index += 1;
    }
    None
}

fn parse_fields(body: &str) -> Vec<FieldDef> {
    let mut fields = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let (declaration, tags) = match line.find('`') {
            Some(index) => {
                let after = &line[index + 1..];
                let end = after.find('`').unwrap_or(after.len());
                (&line[..index], &after[..end])
            }
            None => (line, ""),
        };
        let declaration = declaration.trim();
        if declaration.is_empty() {
            continue;
        }

        let parts: Vec<&str> = declaration.split_whitespace().collect();
        let tag_set = parse_tags(tags);
        if parts.len() == 1 {
            let type_expr = parts[0].trim_start_matches('*');
            fields.push(FieldDef {
                name: type_expr.to_string(),
                json_name: None,
                form_name: tag_set.form.clone(),
                uri_name: tag_set.uri.clone(),
                kind: FieldKind::Object(type_name(type_expr)),
                required: tag_set.required,
                example: tag_set.example.clone(),
                embedded: true,
                skip_json: tag_set.skip_json,
            });
            continue;
        }

        let type_expr = parts[parts.len() - 1];
        let names = parts[..parts.len() - 1].join(" ");
        for name in names.split(',').map(str::trim).filter(|name| !name.is_empty()) {
            fields.push(FieldDef {
                name: name.to_string(),
                json_name: if tag_set.skip_json {
                    None
                } else {
                    tag_set.json.clone()
                },
                form_name: tag_set.form.clone(),
                uri_name: tag_set.uri.clone(),
                kind: parse_kind(type_expr),
                required: tag_set.required,
                example: tag_set.example.clone(),
                embedded: false,
                skip_json: tag_set.skip_json,
            });
        }
    }
    fields
}

struct TagSet {
    json: Option<String>,
    form: Option<String>,
    uri: Option<String>,
    required: bool,
    example: Option<String>,
    skip_json: bool,
}

fn parse_tags(tags: &str) -> TagSet {
    let mut set = TagSet {
        json: None,
        form: None,
        uri: None,
        required: false,
        example: None,
        skip_json: false,
    };
    if let Some(value) = tag_value(tags, "json") {
        let name = value.split(',').next().unwrap_or_default().trim();
        if name == "-" {
            set.skip_json = true;
        } else if !name.is_empty() {
            set.json = Some(name.to_string());
        }
    }
    set.form = tag_value(tags, "form").filter(|value| !value.is_empty());
    set.uri = tag_value(tags, "uri").filter(|value| !value.is_empty());
    set.example = tag_value(tags, "example");
    let required = ["binding", "validate"]
        .iter()
        .filter_map(|key| tag_value(tags, key))
        .any(|value| value.split(',').any(|part| part.trim() == "required"));
    set.required = required;
    set
}

fn tag_value(tags: &str, key: &str) -> Option<String> {
    let needle = format!("{key}:\"");
    let start = tags.find(&needle)? + needle.len();
    let rest = &tags[start..];
    let end = rest.find('"').unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

fn parse_kind(type_expr: &str) -> FieldKind {
    let trimmed = type_expr.trim().trim_start_matches('*');
    if let Some(inner) = trimmed.strip_prefix("[]") {
        if inner == "byte" {
            return FieldKind::String;
        }
        return FieldKind::Array(Box::new(parse_kind(inner)));
    }
    if trimmed.starts_with("map[")
        || trimmed == "interface{}"
        || trimmed == "any"
        || trimmed.starts_with("json.RawMessage")
    {
        return FieldKind::Any;
    }
    match trimmed {
        "string" | "time.Time" | "uuid.UUID" => FieldKind::String,
        "int" | "int8" | "int16" | "int32" | "int64" | "uint" | "uint8" | "uint16"
        | "uint32" | "uint64" | "float32" | "float64" | "json.Number" => FieldKind::Number,
        "bool" => FieldKind::Bool,
        other => FieldKind::Object(type_name(other)),
    }
}

#[cfg(test)]
#[path = "go_types_tests.rs"]
mod tests;
