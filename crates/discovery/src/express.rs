use cottonapi_core::Request;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::comments::{strip, CommentSyntax};
use crate::express_modules::{module_exports, parse_bindings, resolve_spec};
use crate::express_syntax::{
    first_argument, is_identifier, matching, normalize, read_word, receiver_before, skip_space,
    split_top_level,
};
use crate::scan::SourceFile;
use crate::util::{join_segments, join_url, literal_in_expression, read_string_literal, request};

const ROUTE_METHODS: &[&str] = &[
    "get", "post", "put", "patch", "delete", "options", "head", "all",
];

#[derive(Debug, Clone)]
enum Target {
    Module(String),
    Variable(String),
    Member(String, String),
}

#[derive(Debug, Clone)]
struct Mount {
    prefix: String,
    target: Target,
}

struct Loaded {
    path: PathBuf,
    relative: String,
    bindings: BTreeMap<String, String>,
    mounts: Vec<Mount>,
    routes: Vec<(String, String)>,
}

pub fn extract(files: &[SourceFile], repo_base: Option<&str>) -> (Vec<Request>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut loaded = Vec::new();
    for file in files {
        match fs::read_to_string(&file.path) {
            Ok(source) => loaded.push(analyze(&file.path, &file.relative, &source)),
            Err(error) => warnings.push(format!("{}: cannot read file: {error}", file.relative)),
        }
    }

    let by_path: BTreeMap<PathBuf, usize> = loaded
        .iter()
        .enumerate()
        .map(|(index, item)| (normalize(&item.path), index))
        .collect();
    let prefixes = compute_prefixes(&loaded, &by_path);

    let mut requests = Vec::new();
    for item in &loaded {
        let file_prefixes: Vec<String> = prefixes
            .get(&normalize(&item.path))
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let file_prefixes = if file_prefixes.is_empty() {
            vec![String::new()]
        } else {
            file_prefixes
        };
        for prefix in &file_prefixes {
            for (method, route_path) in &item.routes {
                let path = join_segments(&[prefix, route_path]);
                let url = join_url(repo_base, &path);
                let name = format!("{method} {path}");
                requests.push(request(method, url, name, Some(item.relative.as_str())));
            }
        }
    }

    (requests, warnings)
}

fn analyze(path: &Path, relative: &str, source: &str) -> Loaded {
    let stripped = strip(source, CommentSyntax::javascript());
    let bindings = parse_bindings(&stripped);
    let routers = bindings
        .iter()
        .filter(|(name, spec)| (spec.as_str() == "express" && name.as_str() != "express"))
        .map(|(name, _)| name.clone())
        .chain(
            ["app", "router"]
                .iter()
                .filter(|name| stripped.contains(&format!("{name}.")))
                .map(|name| name.to_string()),
        )
        .collect::<BTreeSet<_>>();

    Loaded {
        path: path.to_path_buf(),
        relative: relative.to_string(),
        mounts: parse_mounts(&stripped, &routers),
        routes: parse_routes(&stripped, &routers),
        bindings,
    }
}

fn compute_prefixes(
    loaded: &[Loaded],
    by_path: &BTreeMap<PathBuf, usize>,
) -> BTreeMap<PathBuf, BTreeSet<String>> {
    let mut prefixes: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    let mut mounted: BTreeSet<PathBuf> = BTreeSet::new();
    for item in loaded {
        for mount in &item.mounts {
            if let Some(target) = resolve_target(item, &mount.target, by_path) {
                mounted.insert(target);
            }
        }
    }
    for item in loaded {
        let key = normalize(&item.path);
        if !mounted.contains(&key) {
            prefixes.entry(key).or_default().insert(String::new());
        }
    }
    for _ in 0..16 {
        let mut changed = false;
        for item in loaded {
            let source_key = normalize(&item.path);
            let Some(source_prefixes) = prefixes.get(&source_key).cloned() else {
                continue;
            };
            for mount in &item.mounts {
                let Some(target) = resolve_target(item, &mount.target, by_path) else {
                    continue;
                };
                let entry = prefixes.entry(target).or_default();
                for prefix in &source_prefixes {
                    changed |= entry.insert(join_segments(&[prefix, &mount.prefix]));
                }
            }
        }
        if !changed {
            break;
        }
    }
    prefixes
}

fn resolve_target(
    source: &Loaded,
    target: &Target,
    by_path: &BTreeMap<PathBuf, usize>,
) -> Option<PathBuf> {
    match target {
        Target::Module(spec) => resolve_spec(source.path.parent()?, spec),
        Target::Variable(name) => {
            let spec = source.bindings.get(name)?;
            resolve_spec(source.path.parent()?, spec)
        }
        Target::Member(variable, member) => {
            let spec = source.bindings.get(variable)?;
            let base = resolve_spec(source.path.parent()?, spec)?;
            let member_spec = module_exports(&base).get(member)?.clone();
            resolve_spec(base.parent()?, &member_spec)
        }
    }
    .filter(|path| by_path.contains_key(&normalize(path)))
}

fn parse_mounts(source: &str, routers: &BTreeSet<String>) -> Vec<Mount> {
    let mut mounts = Vec::new();
    let chars: Vec<char> = source.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if matches!(chars[index], '\'' | '"' | '`') {
            if let Some((_, end)) = read_string_literal(&chars, index) {
                index = end;
                continue;
            }
        }
        if chars[index] == '.' && chars[index..].starts_with(&['.', 'u', 's', 'e', '(']) {
            let receiver = receiver_before(&chars, index);
            if routers.contains(&receiver) {
                if let Some(close) = matching(&chars, index + ".use".len(), '(', ')') {
                    let arguments: String = chars[index + ".use(".len()..close].iter().collect();
                    if let Some(mount) = build_mount(&arguments) {
                        mounts.push(mount);
                    }
                    index = close + 1;
                    continue;
                }
            }
        }
        index += 1;
    }
    mounts
}

fn build_mount(arguments: &str) -> Option<Mount> {
    let args = split_top_level(arguments);
    let mut prefix = String::new();
    if let Some(first) = args.first() {
        if let Some(value) = literal_in_expression(first) {
            if value.starts_with('/') {
                prefix = value;
            }
        }
    }
    let target = args
        .iter()
        .rev()
        .find_map(|argument| parse_target(argument))?;
    Some(Mount { prefix, target })
}

fn parse_target(argument: &str) -> Option<Target> {
    let trimmed = argument.trim();
    if trimmed.starts_with("require(") {
        return literal_in_expression(trimmed).map(Target::Module);
    }
    if is_identifier(trimmed) {
        return Some(Target::Variable(trimmed.to_string()));
    }
    let (left, right) = trimmed.split_once('.')?;
    if is_identifier(left) && is_identifier(right) {
        return Some(Target::Member(left.to_string(), right.to_string()));
    }
    None
}

fn parse_routes(source: &str, routers: &BTreeSet<String>) -> Vec<(String, String)> {
    let mut routes = Vec::new();
    let chars: Vec<char> = source.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if matches!(chars[index], '\'' | '"' | '`') {
            if let Some((_, end)) = read_string_literal(&chars, index) {
                index = end;
                continue;
            }
        }
        if chars[index] != '.' {
            index += 1;
            continue;
        }
        let (method, method_end) = read_word(&chars, index + 1);
        if !ROUTE_METHODS.contains(&method.as_str()) {
            index += 1;
            continue;
        }
        let receiver = receiver_before(&chars, index);
        if !routers.contains(&receiver) {
            index += 1;
            continue;
        }
        let Some(open) = skip_space(&chars, method_end) else {
            index += 1;
            continue;
        };
        if chars.get(open) != Some(&'(') {
            index += 1;
            continue;
        }
        let rest: String = chars[open + 1..].iter().collect();
        let argument = first_argument(&rest);
        if let Some(route_path) = literal_in_expression(&argument) {
            if route_path.starts_with('/') || route_path.starts_with('*') {
                let normalized = if method == "all" {
                    "ANY".to_string()
                } else {
                    method.to_ascii_uppercase()
                };
                routes.push((normalized, route_path));
            }
        }
        index = open + 1;
    }
    routes
}

#[cfg(test)]
#[path = "express_tests.rs"]
mod tests;
