use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Method(String);

impl Method {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into().trim().to_ascii_uppercase())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_read_only(&self) -> bool {
        matches!(self.0.as_str(), "GET" | "HEAD" | "OPTIONS" | "TRACE")
    }

    pub fn has_body(&self) -> bool {
        !matches!(self.0.as_str(), "GET" | "HEAD" | "TRACE")
    }
}

impl Default for Method {
    fn default() -> Self {
        Self::new("GET")
    }
}

impl fmt::Display for Method {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for Method {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for Method {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl Serialize for Method {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Method {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::new(raw))
    }
}

#[cfg(test)]
mod tests {
    use super::Method;

    #[test]
    fn normalizes_case_and_padding() {
        assert_eq!(Method::new(" post ").as_str(), "POST");
    }

    #[test]
    fn classifies_read_only_methods() {
        assert!(Method::new("get").is_read_only());
        assert!(!Method::new("post").is_read_only());
    }

    #[test]
    fn round_trips_through_json() {
        let method = Method::new("patch");
        let encoded = serde_json::to_string(&method).expect("serialize");
        assert_eq!(encoded, "\"PATCH\"");
        let decoded: Method = serde_json::from_str(&encoded).expect("deserialize");
        assert_eq!(decoded, method);
    }
}
