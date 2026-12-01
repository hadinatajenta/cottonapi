use crate::schema::{scalar_to_string, segments_to_strings, Query, Url, UrlField};
use cottonapi_core::KeyValue;

#[derive(Debug, Default)]
pub struct ParsedUrl {
    pub url: String,
    pub query: Vec<KeyValue>,
    pub path_params: Vec<KeyValue>,
}

pub fn parse_url(field: Option<&UrlField>) -> ParsedUrl {
    let Some(field) = field else {
        return ParsedUrl::default();
    };

    let url = match field {
        UrlField::Raw(raw) => Url {
            raw: Some(raw.clone()),
            ..Url::default()
        },
        UrlField::Structured(structured) => structured.clone(),
    };

    let mut parsed = ParsedUrl {
        url: url.raw.clone().unwrap_or_default(),
        query: url.query.iter().map(query_pair).collect(),
        path_params: url
            .variable
            .iter()
            .map(|variable| KeyValue {
                name: variable.key.clone(),
                value: variable
                    .value
                    .as_ref()
                    .and_then(scalar_to_string)
                    .unwrap_or_default(),
                enabled: !variable.disabled,
                description: None,
            })
            .collect(),
    };

    if parsed.url.is_empty() {
        parsed.url = compose(&url);
    }

    if parsed.query.is_empty() {
        parsed.query = query_from_raw(&mut parsed.url);
    } else if let Some((base, _)) = parsed.url.split_once('?') {
        parsed.url = base.to_string();
    }

    parsed
}

fn compose(url: &Url) -> String {
    let protocol = url
        .protocol
        .clone()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "https".to_string());

    let host = url
        .host
        .as_ref()
        .map(segments_to_strings)
        .unwrap_or_default()
        .join(".");

    let port = url
        .port
        .as_ref()
        .and_then(scalar_to_string)
        .filter(|value| !value.is_empty())
        .map(|value| format!(":{value}"))
        .unwrap_or_default();

    let path = url
        .path
        .as_ref()
        .map(segments_to_strings)
        .unwrap_or_default()
        .join("/");

    if path.is_empty() {
        format!("{protocol}://{host}{port}")
    } else {
        format!("{protocol}://{host}{port}/{path}")
    }
}

fn query_pair(query: &Query) -> KeyValue {
    KeyValue {
        name: query.key.clone(),
        value: query
            .value
            .as_ref()
            .and_then(scalar_to_string)
            .unwrap_or_default(),
        enabled: !query.disabled,
        description: query.description.clone().into_text(),
    }
}

fn query_from_raw(url: &mut String) -> Vec<KeyValue> {
    let Some((base, rest)) = url.split_once('?') else {
        return Vec::new();
    };
    let base = base.to_string();
    let pairs = rest
        .split('&')
        .filter(|chunk| !chunk.is_empty())
        .map(|chunk| {
            let (name, value) = chunk.split_once('=').unwrap_or((chunk, ""));
            KeyValue::new(name, value)
        })
        .collect();
    *url = base;
    pairs
}

#[cfg(test)]
mod tests {
    use super::parse_url;
    use crate::schema::{Query, Url, UrlField, Variable};

    #[test]
    fn reads_raw_url_with_query() {
        let field = UrlField::Raw("https://api.dev/users?page=2&q=ali".to_string());
        let parsed = parse_url(Some(&field));
        assert_eq!(parsed.url, "https://api.dev/users");
        assert_eq!(parsed.query.len(), 2);
        assert_eq!(parsed.query[0].name, "page");
        assert_eq!(parsed.query[1].value, "ali");
    }

    #[test]
    fn composes_from_segments() {
        let field = UrlField::Structured(Url {
            protocol: Some("https".into()),
            host: Some(serde_json::json!(["api", "dev"])),
            path: Some(serde_json::json!(["v1", "users"])),
            ..Url::default()
        });
        let parsed = parse_url(Some(&field));
        assert_eq!(parsed.url, "https://api.dev/v1/users");
    }

    #[test]
    fn prefers_structured_query_and_strips_raw_query() {
        let field = UrlField::Structured(Url {
            raw: Some("https://api.dev/users?page=1".into()),
            query: vec![Query {
                key: "page".into(),
                value: Some(serde_json::json!("2")),
                disabled: true,
                description: Default::default(),
            }],
            ..Url::default()
        });
        let parsed = parse_url(Some(&field));
        assert_eq!(parsed.url, "https://api.dev/users");
        assert_eq!(parsed.query.len(), 1);
        assert!(!parsed.query[0].enabled);
    }

    #[test]
    fn reads_path_variables() {
        let field = UrlField::Structured(Url {
            raw: Some("https://api.dev/users/:id".into()),
            variable: vec![Variable {
                key: "id".into(),
                value: Some(serde_json::json!("7")),
                disabled: false,
                enabled: None,
                kind: None,
            }],
            ..Url::default()
        });
        let parsed = parse_url(Some(&field));
        assert_eq!(parsed.path_params[0].name, "id");
        assert_eq!(parsed.path_params[0].value, "7");
    }

    #[test]
    fn composes_host_only() {
        let field = UrlField::Structured(Url {
            host: Some(serde_json::json!("api.dev")),
            ..Url::default()
        });
        assert_eq!(parse_url(Some(&field)).url, "https://api.dev");
    }
}
