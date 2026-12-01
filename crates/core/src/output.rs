use crate::model::Collection;

#[derive(Debug, Clone)]
pub struct ImportOutput {
    pub collection: Collection,
    pub warnings: Vec<String>,
}

impl ImportOutput {
    pub fn new(collection: Collection) -> Self {
        Self {
            collection,
            warnings: Vec::new(),
        }
    }

    pub fn with_warnings(collection: Collection, warnings: Vec<String>) -> Self {
        Self {
            collection,
            warnings,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ImportOutput;
    use crate::model::Collection;

    #[test]
    fn starts_without_warnings() {
        let output = ImportOutput::new(Collection::new("api"));
        assert!(output.warnings.is_empty());
        assert_eq!(output.collection.name, "api");
    }
}
