use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub expression: bool,
    #[serde(default)]
    pub secret: bool,
}

impl Variable {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            enabled: true,
            expression: false,
            secret: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Environment {
    pub name: String,
    #[serde(default)]
    pub variables: Vec<Variable>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assertion {
    pub expression: String,
    #[serde(default)]
    pub expected: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

impl Assertion {
    pub fn new(expression: impl Into<String>, expected: impl Into<String>) -> Self {
        Self {
            expression: expression.into(),
            expected: expected.into(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scripts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_request: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_response: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests: Option<String>,
}

impl Scripts {
    pub fn is_empty(&self) -> bool {
        self.pre_request.is_none() && self.post_response.is_none() && self.tests.is_none()
    }

    pub fn merge_missing_from(&mut self, fallback: &Scripts) {
        if self.pre_request.is_none() {
            self.pre_request = fallback.pre_request.clone();
        }
        if self.post_response.is_none() {
            self.post_response = fallback.post_response.clone();
        }
        if self.tests.is_none() {
            self.tests = fallback.tests.clone();
        }
    }
}

fn default_enabled() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::{Scripts, Variable};

    #[test]
    fn variables_default_to_enabled() {
        let variable: Variable = serde_json::from_str("{\"name\":\"token\"}").expect("deserialize");
        assert!(variable.enabled);
        assert!(!variable.expression);
        assert!(!variable.secret);
    }

    #[test]
    fn merge_keeps_existing_scripts() {
        let mut own = Scripts {
            pre_request: Some("own".into()),
            ..Scripts::default()
        };
        let fallback = Scripts {
            pre_request: Some("inherited".into()),
            tests: Some("test".into()),
            ..Scripts::default()
        };
        own.merge_missing_from(&fallback);
        assert_eq!(own.pre_request.as_deref(), Some("own"));
        assert_eq!(own.tests.as_deref(), Some("test"));
    }
}
