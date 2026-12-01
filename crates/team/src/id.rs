use ulid::Ulid;

pub fn new_id() -> String {
    Ulid::new().to_string()
}

pub fn ensure_id(id: &mut Option<String>) -> String {
    if let Some(current) = id.as_ref().filter(|current| !current.is_empty()) {
        return current.clone();
    }

    let generated = new_id();
    *id = Some(generated.clone());
    generated
}

#[cfg(test)]
mod tests {
    use super::{ensure_id, new_id};
    use std::collections::HashSet;
    use ulid::Ulid;

    const CROCKFORD_ALPHABET: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

    #[test]
    fn new_id_matches_ulid_format() {
        for _ in 0..100 {
            let generated = new_id();
            assert_eq!(generated.len(), 26, "id {generated} must have 26 characters");
            assert!(
                generated.chars().all(|character| CROCKFORD_ALPHABET.contains(character)),
                "id {generated} contains characters outside Crockford base32"
            );
            assert!(
                Ulid::from_string(&generated).is_ok(),
                "id {generated} must parse as ULID"
            );
        }
    }

    #[test]
    fn new_ids_are_unique() {
        let generated: HashSet<String> = (0..1000).map(|_| new_id()).collect();
        assert_eq!(generated.len(), 1000);
    }

    #[test]
    fn ensure_id_keeps_existing_value() {
        let mut slot = Some(String::from("existing-id"));
        let resolved = ensure_id(&mut slot);
        assert_eq!(resolved, "existing-id");
        assert_eq!(slot.as_deref(), Some("existing-id"));
    }

    #[test]
    fn ensure_id_replaces_empty_value() {
        let mut empty_slot = Some(String::new());
        let from_empty = ensure_id(&mut empty_slot);
        assert_ulid(&from_empty);
        assert_eq!(empty_slot.as_deref(), Some(from_empty.as_str()));

        let mut missing_slot: Option<String> = None;
        let from_missing = ensure_id(&mut missing_slot);
        assert_ulid(&from_missing);
        assert_eq!(missing_slot.as_deref(), Some(from_missing.as_str()));
    }

    fn assert_ulid(candidate: &str) {
        assert_eq!(candidate.len(), 26);
        assert!(Ulid::from_string(candidate).is_ok());
    }
}
