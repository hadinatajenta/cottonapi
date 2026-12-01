use crate::lexer::RawBlock;
use crate::pairs::parse_pairs;
use cottonapi_core::{Body, FormPart, RawLanguage};

pub(crate) fn build_body(blocks: &[RawBlock], warnings: &mut Vec<String>) -> Body {
    let find = |name: &str| blocks.iter().find(|block| block.name == name);
    let declared: Vec<&str> = blocks
        .iter()
        .filter(|block| block.name.starts_with("body:") && block.name != "body:graphql:vars")
        .map(|block| block.name.as_str())
        .collect();
    if declared.len() > 1 {
        warnings.push(format!(
            "multiple body blocks ({}); only one is kept",
            declared.join(", ")
        ));
    }

    if let Some(block) = find("body:json") {
        return Body::raw(RawLanguage::Json, block.body.clone());
    }
    if let Some(block) = find("body:text") {
        return Body::raw(RawLanguage::Text, block.body.clone());
    }
    if let Some(block) = find("body:xml") {
        return Body::raw(RawLanguage::Xml, block.body.clone());
    }
    if let Some(block) = find("body:sparql") {
        return Body::raw(RawLanguage::Sparql, block.body.clone());
    }
    if let Some(block) = find("body:html") {
        return Body::raw(RawLanguage::Html, block.body.clone());
    }
    if let Some(block) = find("body:javascript") {
        return Body::raw(RawLanguage::Javascript, block.body.clone());
    }
    if let Some(block) = find("body:graphql") {
        return Body::Graphql {
            query: block.body.clone(),
            variables: find("body:graphql:vars").map(|vars| vars.body.clone()),
        };
    }
    if let Some(block) = find("body:form-urlencoded") {
        return Body::FormUrlEncoded {
            parts: pairs_to_form_parts(&block.body, false),
        };
    }
    if let Some(block) = find("body:multipart-form") {
        return Body::Multipart {
            parts: pairs_to_form_parts(&block.body, true),
        };
    }
    if let Some(block) = find("body:file") {
        return Body::File {
            parts: pairs_to_form_parts(&block.body, true),
        };
    }
    if let Some(block) = find("body:grpc").or_else(|| find("body:ws")) {
        return Body::raw(RawLanguage::Json, block.body.clone());
    }

    Body::None
}

fn pairs_to_form_parts(body: &str, allow_files: bool) -> Vec<FormPart> {
    parse_pairs(body)
        .into_iter()
        .map(|pair| {
            let mut part = FormPart::text(pair.name, pair.value.clone());
            part.enabled = pair.enabled;
            part.content_type = pair
                .content_type
                .clone()
                .or_else(|| annotation_argument(&pair.value, "contentType"));
            if allow_files {
                if let Some(path) = annotation_argument(&pair.value, "file") {
                    part.kind = cottonapi_core::FormPartKind::File;
                    part.value = path;
                    return part;
                }
            }
            part.value = strip_annotations(&pair.value);
            part
        })
        .collect()
}

fn annotation_argument(value: &str, name: &str) -> Option<String> {
    let marker = format!("@{name}(");
    let start = value.find(&marker)? + marker.len();
    let rest = &value[start..];
    let end = rest.find(')')?;
    Some(rest[..end].to_string())
}

fn strip_annotations(value: &str) -> String {
    let mut result = value.to_string();
    for name in ["file", "contentType"] {
        let marker = format!("@{name}(");
        if let Some(start) = result.find(&marker) {
            let mut end = start + marker.len();
            if let Some(offset) = result[start..].find(')') {
                end = start + offset + 1;
            }
            result.replace_range(start..end, "");
        }
    }
    result.trim().to_string()
}
