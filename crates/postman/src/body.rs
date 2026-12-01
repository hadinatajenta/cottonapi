use crate::schema::{scalar_to_string, Body as PostmanBody, FormParam};
use cottonapi_core::{Body, FormPart, FormPartKind, RawLanguage};

pub fn map_body(body: Option<&PostmanBody>, warnings: &mut Vec<String>) -> Body {
    let Some(body) = body else {
        return Body::None;
    };

    let mode = body.mode.as_deref().unwrap_or("raw");
    match mode {
        "raw" => {
            let content = body.raw.clone().unwrap_or_default();
            if content.is_empty() {
                return Body::None;
            }
            let language = body
                .options
                .as_ref()
                .and_then(|options| options.raw.as_ref())
                .and_then(|raw| raw.language.as_deref())
                .map(raw_language)
                .unwrap_or(RawLanguage::Text);
            Body::raw(language, content)
        }
        "graphql" => {
            let graphql = body.graphql.clone().unwrap_or_default();
            Body::Graphql {
                query: graphql.query.unwrap_or_default(),
                variables: graphql
                    .variables
                    .as_ref()
                    .and_then(scalar_to_string)
                    .filter(|value| !value.is_empty()),
            }
        }
        "urlencoded" => Body::FormUrlEncoded {
            parts: body.urlencoded.iter().map(text_part).collect(),
        },
        "formdata" => Body::Multipart {
            parts: body.formdata.iter().map(form_part).collect(),
        },
        "file" => Body::File {
            parts: body
                .file
                .as_ref()
                .and_then(|file| file.src.as_ref())
                .and_then(scalar_to_string)
                .map(|path| vec![FormPart::file("file", path)])
                .unwrap_or_default(),
        },
        other => {
            warnings.push(format!("unsupported body mode `{other}`"));
            Body::None
        }
    }
}

fn raw_language(language: &str) -> RawLanguage {
    match language.to_ascii_lowercase().as_str() {
        "json" => RawLanguage::Json,
        "xml" => RawLanguage::Xml,
        "html" => RawLanguage::Html,
        "javascript" => RawLanguage::Javascript,
        "sparql" => RawLanguage::Sparql,
        _ => RawLanguage::Text,
    }
}

fn text_part(param: &FormParam) -> FormPart {
    let mut part = FormPart::text(param.key.clone(), value_of(param));
    part.enabled = !param.disabled;
    part.content_type = param.content_type.clone();
    part
}

fn form_part(param: &FormParam) -> FormPart {
    let is_file = param.kind.as_deref() == Some("file") || param.src.is_some();
    let mut part = if is_file {
        FormPart::file(param.key.clone(), value_of(param))
    } else {
        FormPart::text(param.key.clone(), value_of(param))
    };
    part.enabled = !param.disabled;
    part.content_type = param.content_type.clone();
    part.kind = if is_file {
        FormPartKind::File
    } else {
        FormPartKind::Text
    };
    part
}

fn value_of(param: &FormParam) -> String {
    param
        .src
        .as_ref()
        .and_then(scalar_to_string)
        .or_else(|| param.value.as_ref().and_then(scalar_to_string))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::map_body;
    use crate::schema::Body as PostmanBody;
    use cottonapi_core::{Body, FormPartKind, RawLanguage};

    fn warnings() -> Vec<String> {
        Vec::new()
    }

    #[test]
    fn maps_raw_json_body() {
        let body = PostmanBody {
            mode: Some("raw".into()),
            raw: Some("{\"a\":1}".into()),
            options: Some(
                serde_json::from_value(serde_json::json!({
                    "raw": { "language": "json" }
                }))
                .expect("options"),
            ),
            ..PostmanBody::default()
        };
        let mut notes = warnings();
        let mapped = map_body(Some(&body), &mut notes);
        let Body::Raw { language, content } = mapped else {
            panic!("expected raw");
        };
        assert_eq!(language, RawLanguage::Json);
        assert_eq!(content, "{\"a\":1}");
    }

    #[test]
    fn maps_urlencoded_parts() {
        let body: PostmanBody = serde_json::from_value(serde_json::json!({
            "mode": "urlencoded",
            "urlencoded": [
                { "key": "a", "value": "1" },
                { "key": "b", "value": "2", "disabled": true }
            ]
        }))
        .expect("body");
        let mut notes = warnings();
        let Body::FormUrlEncoded { parts } = map_body(Some(&body), &mut notes) else {
            panic!("expected form");
        };
        assert_eq!(parts.len(), 2);
        assert!(!parts[1].enabled);
    }

    #[test]
    fn maps_formdata_files() {
        let body: PostmanBody = serde_json::from_value(serde_json::json!({
            "mode": "formdata",
            "formdata": [
                { "key": "name", "value": "x", "type": "text" },
                { "key": "upload", "src": "/tmp/a.png", "type": "file" }
            ]
        }))
        .expect("body");
        let mut notes = warnings();
        let Body::Multipart { parts } = map_body(Some(&body), &mut notes) else {
            panic!("expected multipart");
        };
        assert_eq!(parts[1].kind, FormPartKind::File);
        assert_eq!(parts[1].value, "/tmp/a.png");
    }

    #[test]
    fn maps_graphql_variables() {
        let body: PostmanBody = serde_json::from_value(serde_json::json!({
            "mode": "graphql",
            "graphql": { "query": "query { me { id } }", "variables": "{\"a\":1}" }
        }))
        .expect("body");
        let mut notes = warnings();
        let Body::Graphql { query, variables } = map_body(Some(&body), &mut notes) else {
            panic!("expected graphql");
        };
        assert!(query.contains("me"));
        assert_eq!(variables.as_deref(), Some("{\"a\":1}"));
    }

    #[test]
    fn warns_on_unknown_mode() {
        let body = PostmanBody {
            mode: Some("binary".into()),
            ..PostmanBody::default()
        };
        let mut notes = warnings();
        assert!(map_body(Some(&body), &mut notes).is_empty());
        assert_eq!(notes.len(), 1);
    }
}
