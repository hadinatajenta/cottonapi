use crate::{AssertionResult, ResponseData};
use cottonapi_core::Assertion;
use serde_json::Value;

#[derive(Debug, Clone)]
enum EvalValue {
    Undefined,
    Json(Value),
}

impl EvalValue {
    fn display(&self) -> String {
        match self {
            Self::Undefined => "undefined".to_string(),
            Self::Json(Value::Null) => "null".to_string(),
            Self::Json(Value::String(s)) => s.clone(),
            Self::Json(Value::Bool(b)) => b.to_string(),
            Self::Json(Value::Number(n)) => n.to_string(),
            Self::Json(other) => other.to_string(),
        }
    }
}

pub fn evaluate_assertions(assertions: &[Assertion], response: &ResponseData) -> Vec<AssertionResult> {
    let parsed_body = serde_json::from_slice::<Value>(&response.body).ok();
    let raw_body = response.body_text();

    assertions
        .iter()
        .filter(|assertion| assertion.enabled)
        .map(|assertion| {
            evaluate_one(assertion, response, parsed_body.as_ref(), &raw_body)
        })
        .collect()
}

fn evaluate_one(
    assertion: &Assertion,
    response: &ResponseData,
    parsed_body: Option<&Value>,
    raw_body: &str,
) -> AssertionResult {
    let expr = assertion.expression.trim();
    let actual = resolve_expression(expr, response, parsed_body, raw_body);
    let actual_str = actual.display();
    let expected = assertion.expected.trim();

    let outcome = check_expected(expr, &actual, expected, parsed_body.is_some(), raw_body);

    match outcome {
        Ok(true) => AssertionResult {
            expression: assertion.expression.clone(),
            expected: assertion.expected.clone(),
            actual: actual_str,
            passed: true,
            message: None,
        },
        Ok(false) => AssertionResult {
            expression: assertion.expression.clone(),
            expected: assertion.expected.clone(),
            actual: actual_str.clone(),
            passed: false,
            message: Some(format!(
                "expected `{expr}` ({actual_str}) to satisfy `{expected}`"
            )),
        },
        Err(reason) => AssertionResult {
            expression: assertion.expression.clone(),
            expected: assertion.expected.clone(),
            actual: actual_str,
            passed: false,
            message: Some(reason),
        },
    }
}

fn resolve_expression(
    expr: &str,
    response: &ResponseData,
    parsed_body: Option<&Value>,
    raw_body: &str,
) -> EvalValue {
    if expr == "res.status" {
        return EvalValue::Json(Value::Number(response.status.into()));
    }
    if expr == "res.responseTime" {
        return EvalValue::Json(Value::Number(response.elapsed_ms.into()));
    }
    if let Some(header_name) = parse_header_expr(expr) {
        return response
            .headers
            .iter()
            .find(|h| h.enabled && h.name.eq_ignore_ascii_case(&header_name))
            .map(|h| EvalValue::Json(Value::String(h.value.clone())))
            .unwrap_or(EvalValue::Undefined);
    }
    if expr == "res.body" {
        return match parsed_body {
            Some(v) => EvalValue::Json(v.clone()),
            None => EvalValue::Json(Value::String(raw_body.to_string())),
        };
    }
    if let Some(rest) = expr.strip_prefix("res.body") {
        if rest.starts_with('.') || rest.starts_with('[') {
            let Some(root) = parsed_body else {
                return EvalValue::Undefined;
            };
            return resolve_json_path(root, rest);
        }
    }
    EvalValue::Undefined
}

fn parse_header_expr(expr: &str) -> Option<String> {
    let rest = expr.strip_prefix("res.headers")?;
    if let Some(name) = rest.strip_prefix('.') {
        let trimmed = name.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if let Some(inner) = rest.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let unquoted = strip_quotes(inner.trim());
        return (!unquoted.is_empty()).then(|| unquoted.to_string());
    }
    None
}

fn resolve_json_path(root: &Value, path: &str) -> EvalValue {
    let mut current = root;
    let mut rest = path;

    while !rest.is_empty() {
        if let Some(after_dot) = rest.strip_prefix('.') {
            let end = after_dot.find(['.', '[']).unwrap_or(after_dot.len());
            let key = &after_dot[..end];
            if key.is_empty() {
                return EvalValue::Undefined;
            }
            match current.get(key) {
                Some(next) => current = next,
                None => return EvalValue::Undefined,
            }
            rest = &after_dot[end..];
        } else if let Some(after_open) = rest.strip_prefix('[') {
            let Some(close) = after_open.find(']') else {
                return EvalValue::Undefined;
            };
            let idx_raw = after_open[..close].trim();
            if let Ok(idx) = idx_raw.parse::<usize>() {
                match current.get(idx) {
                    Some(next) => current = next,
                    None => return EvalValue::Undefined,
                }
            } else {
                let key = strip_quotes(idx_raw);
                match current.get(key) {
                    Some(next) => current = next,
                    None => return EvalValue::Undefined,
                }
            }
            rest = &after_open[close + 1..];
        } else {
            return EvalValue::Undefined;
        }
    }

    EvalValue::Json(current.clone())
}

fn check_expected(
    expr: &str,
    actual: &EvalValue,
    expected: &str,
    body_is_json: bool,
    raw_body: &str,
) -> Result<bool, String> {
    match expected {
        "isDefined" => return Ok(!matches!(actual, EvalValue::Undefined)),
        "isUndefined" => return Ok(matches!(actual, EvalValue::Undefined)),
        "isNull" => return Ok(matches!(actual, EvalValue::Json(Value::Null))),
        "isNotNull" => return Ok(matches!(actual, EvalValue::Json(v) if !v.is_null())),
        "isString" => return Ok(matches!(actual, EvalValue::Json(Value::String(_)))),
        "isNumber" => return Ok(matches!(actual, EvalValue::Json(Value::Number(_)))),
        "isBoolean" => return Ok(matches!(actual, EvalValue::Json(Value::Bool(_)))),
        "isArray" => return Ok(matches!(actual, EvalValue::Json(Value::Array(_)))),
        "isJson" => {
            if expr == "res.body" {
                return Ok(body_is_json);
            }
            return Ok(match actual {
                EvalValue::Undefined => false,
                EvalValue::Json(Value::String(s)) => serde_json::from_str::<Value>(s).is_ok(),
                EvalValue::Json(_) => true,
            });
        }
        "isEmpty" => return Ok(is_empty(actual)),
        "isNotEmpty" => return Ok(!is_empty(actual)),
        _ => {}
    }

    if let Some(arg) = split_operator(expected, "eq") {
        return Ok(values_equal(actual, arg));
    }
    if let Some(arg) = split_operator(expected, "neq") {
        return Ok(!values_equal(actual, arg));
    }
    if let Some(arg) = split_operator(expected, "gt") {
        return compare_numbers(actual, arg, |a, b| a > b);
    }
    if let Some(arg) = split_operator(expected, "gte") {
        return compare_numbers(actual, arg, |a, b| a >= b);
    }
    if let Some(arg) = split_operator(expected, "lt") {
        return compare_numbers(actual, arg, |a, b| a < b);
    }
    if let Some(arg) = split_operator(expected, "lte") {
        return compare_numbers(actual, arg, |a, b| a <= b);
    }
    if let Some(arg) = split_operator(expected, "contains") {
        return Ok(value_contains(expr, actual, arg, raw_body));
    }
    if let Some(arg) = split_operator(expected, "notContains") {
        return Ok(!value_contains(expr, actual, arg, raw_body));
    }
    if let Some(arg) = split_operator(expected, "startsWith") {
        let needle = strip_quotes(arg);
        return Ok(string_target(expr, actual, raw_body).is_some_and(|s| s.starts_with(needle)));
    }
    if let Some(arg) = split_operator(expected, "endsWith") {
        let needle = strip_quotes(arg);
        return Ok(string_target(expr, actual, raw_body).is_some_and(|s| s.ends_with(needle)));
    }
    if let Some(arg) = split_operator(expected, "length") {
        let expected_len: usize = strip_quotes(arg)
            .parse()
            .map_err(|_| format!("invalid length operand `{arg}`"))?;
        return Ok(value_length(actual) == Some(expected_len));
    }
    if let Some(list_raw) = expected.strip_prefix("in").map(str::trim_start) {
        if list_raw.starts_with('[') && list_raw.ends_with(']') {
            let inner = &list_raw[1..list_raw.len() - 1];
            let matched = inner
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .any(|item| values_equal(actual, item));
            return Ok(matched);
        }
    }

    Ok(values_equal(actual, expected))
}

fn split_operator<'a>(expected: &'a str, op: &str) -> Option<&'a str> {
    let rest = expected.strip_prefix(op)?;
    let first = rest.chars().next()?;
    first.is_whitespace().then(|| rest.trim())
}

fn strip_quotes(s: &str) -> &str {
    let trimmed = s.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        return &trimmed[1..trimmed.len() - 1];
    }
    trimmed
}

fn is_quoted(s: &str) -> bool {
    let trimmed = s.trim();
    trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
}

fn values_equal(actual: &EvalValue, raw_expected: &str) -> bool {
    let EvalValue::Json(actual_val) = actual else {
        return false;
    };
    let expected = raw_expected.trim();

    if !is_quoted(expected) {
        if expected == "null" {
            return actual_val.is_null();
        }
        if let Ok(b) = expected.parse::<bool>() {
            return actual_val.as_bool() == Some(b);
        }
        if let Ok(exp_num) = expected.parse::<f64>() {
            if let Some(act_num) = actual_val.as_f64() {
                return (act_num - exp_num).abs() <= f64::EPSILON;
            }
        }
    }

    let unquoted = strip_quotes(expected);
    match actual_val {
        Value::String(s) => s == unquoted,
        Value::Number(n) => n.to_string() == unquoted,
        Value::Bool(b) => b.to_string() == unquoted,
        Value::Null => false,
        other => {
            let serialized = other.to_string();
            serialized == unquoted
        }
    }
}

fn compare_numbers<F>(actual: &EvalValue, raw_expected: &str, cmp: F) -> Result<bool, String>
where
    F: FnOnce(f64, f64) -> bool,
{
    let exp_num: f64 = strip_quotes(raw_expected)
        .parse()
        .map_err(|_| format!("expected numeric operand, got `{raw_expected}`"))?;
    let EvalValue::Json(val) = actual else {
        return Ok(false);
    };
    let Some(act_num) = val
        .as_f64()
        .or_else(|| val.as_str().and_then(|s| s.parse::<f64>().ok()))
    else {
        return Ok(false);
    };
    Ok(cmp(act_num, exp_num))
}

fn string_target<'a>(expr: &str, actual: &'a EvalValue, raw_body: &'a str) -> Option<&'a str> {
    if expr == "res.body" {
        return Some(raw_body);
    }
    match actual {
        EvalValue::Json(Value::String(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn value_contains(expr: &str, actual: &EvalValue, raw_expected: &str, raw_body: &str) -> bool {
    let needle = strip_quotes(raw_expected);
    if expr == "res.body" {
        return raw_body.contains(needle);
    }
    match actual {
        EvalValue::Json(Value::String(s)) => s.contains(needle),
        EvalValue::Json(Value::Array(items)) => items
            .iter()
            .any(|item| values_equal(&EvalValue::Json(item.clone()), raw_expected)),
        EvalValue::Json(Value::Object(map)) => map.contains_key(needle),
        _ => false,
    }
}

fn is_empty(actual: &EvalValue) -> bool {
    match actual {
        EvalValue::Undefined | EvalValue::Json(Value::Null) => true,
        EvalValue::Json(Value::String(s)) => s.is_empty(),
        EvalValue::Json(Value::Array(arr)) => arr.is_empty(),
        EvalValue::Json(Value::Object(map)) => map.is_empty(),
        EvalValue::Json(_) => false,
    }
}

fn value_length(actual: &EvalValue) -> Option<usize> {
    match actual {
        EvalValue::Json(Value::String(s)) => Some(s.chars().count()),
        EvalValue::Json(Value::Array(arr)) => Some(arr.len()),
        EvalValue::Json(Value::Object(map)) => Some(map.len()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::evaluate_assertions;
    use crate::ResponseData;
    use cottonapi_core::{Assertion, KeyValue};

    fn sample_response() -> ResponseData {
        ResponseData {
            status: 200,
            status_text: "OK".into(),
            http_version: "HTTP/1.1".into(),
            url: "https://api.dev/users".into(),
            headers: vec![
                KeyValue::new("Content-Type", "application/json; charset=utf-8"),
                KeyValue::new("X-Request-Id", "req-123"),
            ],
            body: br#"{"ok":true,"count":3,"empty":"","nullable":null,"user":{"name":"alice"},"tags":["rust","api"]}"#.to_vec(),
            content_type: Some("application/json".into()),
            elapsed_ms: 45,
            ttfb_ms: 20,
            size_bytes: 80,
            truncated: false,
            is_sse: false,
            sse_events: Vec::new(),
            assertions: Vec::new(),
            warnings: Vec::new(),
            script_logs: Vec::new(),
            env_updates: std::collections::BTreeMap::new(),
            var_updates: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn evaluates_all_operators_and_paths() {
        let resp = sample_response();
        let assertions = vec![
            Assertion::new("res.status", "200"),
            Assertion::new("res.status", "eq 200"),
            Assertion::new("res.status", "neq 404"),
            Assertion::new("res.status", "in [200, 201, 204]"),
            Assertion::new("res.responseTime", "lt 500"),
            Assertion::new("res.responseTime", "lte 45"),
            Assertion::new("res.body.count", "gt 2"),
            Assertion::new("res.body.count", "gte 3"),
            Assertion::new("res.headers.content-type", "contains application/json"),
            Assertion::new("res.headers['X-Request-Id']", "startsWith req-"),
            Assertion::new("res.headers[\"X-Request-Id\"]", "endsWith 123"),
            Assertion::new("res.body", "isJson"),
            Assertion::new("res.body.ok", "isBoolean"),
            Assertion::new("res.body.count", "isNumber"),
            Assertion::new("res.body.user.name", "isString"),
            Assertion::new("res.body.user.name", "eq 'alice'"),
            Assertion::new("res.body.tags", "isArray"),
            Assertion::new("res.body.tags", "length 2"),
            Assertion::new("res.body.tags", "contains rust"),
            Assertion::new("res.body.tags", "notContains python"),
            Assertion::new("res.body.tags[1]", "api"),
            Assertion::new("res.body.empty", "isEmpty"),
            Assertion::new("res.body.tags", "isNotEmpty"),
            Assertion::new("res.body.nullable", "isNull"),
            Assertion::new("res.body.user", "isNotNull"),
            Assertion::new("res.body.user", "isDefined"),
            Assertion::new("res.body.missing", "isUndefined"),
        ];

        let results = evaluate_assertions(&assertions, &resp);
        assert_eq!(results.len(), assertions.len());
        for res in &results {
            assert!(res.passed, "failed: {:?} -> {:?}", res.expression, res.message);
        }
    }

    #[test]
    fn skips_disabled_and_reports_failure_details() {
        let resp = sample_response();
        let mut disabled = Assertion::new("res.status", "500");
        disabled.enabled = false;
        let failing = Assertion::new("res.status", "201");

        let results = evaluate_assertions(&[disabled, failing], &resp);
        assert_eq!(results.len(), 1);
        assert!(!results[0].passed);
        assert_eq!(results[0].actual, "200");
        assert!(results[0].message.is_some());
    }
}
