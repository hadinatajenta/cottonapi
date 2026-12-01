const MAX_SLUG_LENGTH: usize = 60;
const FALLBACK_SLUG: &str = "untitled";
const RESERVED_SUFFIX: &str = "-item";
const WINDOWS_RESERVED_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

pub fn slugify(name: &str) -> String {
    let mut characters = String::with_capacity(name.len());

    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            characters.push(character.to_ascii_lowercase());
        } else if !characters.ends_with('-') {
            characters.push('-');
        }
    }

    let trimmed = characters.trim_matches('-');
    let truncated = truncate(trimmed).trim_matches('-');
    let normalized = if truncated.is_empty() {
        FALLBACK_SLUG
    } else {
        truncated
    };

    if WINDOWS_RESERVED_NAMES.contains(&normalized) {
        format!("{normalized}{RESERVED_SUFFIX}")
    } else {
        normalized.to_string()
    }
}

pub fn is_safe_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= MAX_SLUG_LENGTH
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && slug.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

fn truncate(value: &str) -> &str {
    if value.len() <= MAX_SLUG_LENGTH {
        return value;
    }

    let mut boundary = 0;
    for (index, character) in value.char_indices() {
        let next = index + character.len_utf8();
        if next > MAX_SLUG_LENGTH {
            break;
        }
        boundary = next;
    }

    &value[..boundary]
}
