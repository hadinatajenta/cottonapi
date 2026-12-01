use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RawLanguage {
    #[default]
    Json,
    Text,
    Xml,
    Sparql,
    Html,
    Javascript,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormPartKind {
    #[default]
    Text,
    File,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormPart {
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub kind: FormPartKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
}

impl FormPart {
    pub fn text(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            enabled: true,
            kind: FormPartKind::Text,
            content_type: None,
        }
    }

    pub fn file(name: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: path.into(),
            enabled: true,
            kind: FormPartKind::File,
            content_type: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Body {
    #[default]
    None,
    Raw {
        #[serde(default)]
        language: RawLanguage,
        content: String,
    },
    Graphql {
        query: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        variables: Option<String>,
    },
    FormUrlEncoded {
        parts: Vec<FormPart>,
    },
    Multipart {
        parts: Vec<FormPart>,
    },
    File {
        parts: Vec<FormPart>,
    },
}

impl Body {
    pub fn raw(language: RawLanguage, content: impl Into<String>) -> Self {
        Self::Raw {
            language,
            content: content.into(),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Raw { language, .. } => match language {
                RawLanguage::Json => "json",
                RawLanguage::Text => "text",
                RawLanguage::Xml => "xml",
                RawLanguage::Sparql => "sparql",
                RawLanguage::Html => "html",
                RawLanguage::Javascript => "javascript",
            },
            Self::Graphql { .. } => "graphql",
            Self::FormUrlEncoded { .. } => "form-urlencoded",
            Self::Multipart { .. } => "multipart-form",
            Self::File { .. } => "file",
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Self::None)
    }
}

fn default_enabled() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::{Body, FormPart, FormPartKind, RawLanguage};

    #[test]
    fn tags_mode_for_json_output() {
        let body = Body::raw(RawLanguage::Json, "{\"a\":1}");
        let encoded = serde_json::to_value(&body).expect("serialize");
        assert_eq!(encoded["mode"], "raw");
        assert_eq!(encoded["language"], "json");
    }

    #[test]
    fn multipart_parts_keep_file_kind() {
        let body = Body::Multipart {
            parts: vec![
                FormPart::file("upload", "a.png"),
                FormPart::text("name", "x"),
            ],
        };
        let encoded = serde_json::to_value(&body).expect("serialize");
        assert_eq!(encoded["parts"][0]["kind"], "file");
        assert_eq!(encoded["parts"][1]["kind"], "text");
    }

    #[test]
    fn file_part_defaults_to_enabled() {
        let part: FormPart = serde_json::from_str("{\"name\":\"f\"}").expect("deserialize");
        assert!(part.enabled);
        assert_eq!(part.kind, FormPartKind::Text);
    }
}
