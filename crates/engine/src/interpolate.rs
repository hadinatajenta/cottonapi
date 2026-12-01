use cottonapi_core::KeyValue;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static RNG_COUNTER: AtomicU64 = AtomicU64::new(1);

pub fn interpolate(
    input: &str,
    variables: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };

        let raw_token = &after_open[..end];
        let name = raw_token.trim();

        if name.is_empty() {
            out.push_str("{{");
            out.push_str(raw_token);
            out.push_str("}}");
        } else if let Some(dynamic) = resolve_dynamic(name) {
            out.push_str(&dynamic);
        } else if let Some(value) = variables.get(name) {
            out.push_str(value);
        } else {
            out.push_str("{{");
            out.push_str(raw_token);
            out.push_str("}}");
            push_warning_once(warnings, format!("unresolved variable: {name}"));
        }

        rest = &after_open[end + 2..];
    }

    out.push_str(rest);
    out
}

pub fn substitute_path_params(
    url: &str,
    path_params: &[KeyValue],
    variables: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> String {
    let mut params: HashMap<String, String> = HashMap::new();
    for param in path_params.iter().filter(|p| p.enabled) {
        let name = param.name.trim();
        if !name.is_empty() {
            let value = interpolate(&param.value, variables, warnings);
            params.insert(name.to_string(), value);
        }
    }

    if params.is_empty() {
        return url.to_string();
    }

    let path_start = find_path_start(url);
    let path_end = url[path_start..]
        .find(['?', '#'])
        .map(|offset| path_start + offset)
        .unwrap_or(url.len());

    if path_start >= path_end {
        return url.to_string();
    }

    let prefix = &url[..path_start];
    let path = &url[path_start..path_end];
    let suffix = &url[path_end..];

    let mut replaced_path = String::with_capacity(path.len());
    for (idx, segment) in path.split('/').enumerate() {
        if idx > 0 {
            replaced_path.push('/');
        }
        if let Some(name) = segment.strip_prefix(':') {
            if let Some(val) = params.get(name) {
                replaced_path.push_str(val);
                continue;
            }
        } else if let Some(inner) = segment.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            if let Some(val) = params.get(inner) {
                replaced_path.push_str(val);
                continue;
            }
        }
        replaced_path.push_str(segment);
    }

    format!("{prefix}{replaced_path}{suffix}")
}

pub(crate) fn push_warning_once(warnings: &mut Vec<String>, warning: String) {
    if !warnings.iter().any(|existing| existing == &warning) {
        warnings.push(warning);
    }
}

fn find_path_start(url: &str) -> usize {
    if let Some(scheme_end) = url.find("://") {
        let after_scheme = scheme_end + 3;
        return url[after_scheme..]
            .find(['/', '?', '#'])
            .map(|offset| after_scheme + offset)
            .unwrap_or(url.len());
    }
    0
}

fn resolve_dynamic(name: &str) -> Option<String> {
    match name {
        "$timestamp" => {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            Some(secs.to_string())
        }
        "$isoTimestamp" => Some(format_iso_timestamp(SystemTime::now())),
        "$randomInt" => Some((next_random_u64() % 1_000_000).to_string()),
        "$guid" => Some(format_uuid_v4()),
        _ => None,
    }
}

fn format_iso_timestamp(now: SystemTime) -> String {
    let dur = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let total_secs = dur.as_secs();
    let millis = dur.subsec_millis();
    let days = (total_secs / 86_400) as i64;
    let rem = total_secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}.{millis:03}Z")
}

fn next_random_u64() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let seq = RNG_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut x = nanos ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn format_uuid_v4() -> String {
    let a = next_random_u64();
    let b = next_random_u64();
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
    )
}

#[cfg(test)]
mod tests {
    use super::{interpolate, substitute_path_params};
    use cottonapi_core::KeyValue;
    use std::collections::BTreeMap;

    #[test]
    fn interpolates_variables_and_warns_once_for_missing() {
        let mut vars = BTreeMap::new();
        vars.insert("host".into(), "https://api.dev".into());
        vars.insert("id".into(), "42".into());
        let mut warnings = Vec::new();

        let result = interpolate(
            "{{host}}/users/{{id}}/{{missing}}/{{missing}}",
            &vars,
            &mut warnings,
        );
        assert_eq!(result, "https://api.dev/users/42/{{missing}}/{{missing}}");
        assert_eq!(warnings, vec!["unresolved variable: missing"]);
    }

    #[test]
    fn interpolates_builtin_dynamic_variables() {
        let vars = BTreeMap::new();
        let mut warnings = Vec::new();

        let ts = interpolate("{{$timestamp}}", &vars, &mut warnings);
        assert!(ts.parse::<u64>().is_ok());

        let iso = interpolate("{{$isoTimestamp}}", &vars, &mut warnings);
        assert!(iso.ends_with('Z') && iso.contains('T') && iso.len() == 24);

        let rand: u64 = interpolate("{{$randomInt}}", &vars, &mut warnings)
            .parse()
            .expect("number");
        assert!(rand < 1_000_000);

        let guid = interpolate("{{$guid}}", &vars, &mut warnings);
        let parts: Vec<&str> = guid.split('-').collect();
        assert_eq!(parts.len(), 5);
        assert_eq!(guid.len(), 36);
        assert!(parts[2].starts_with('4'));
        assert!(warnings.is_empty());
    }

    #[test]
    fn substitutes_path_params_without_clobbering_ports() {
        let mut vars = BTreeMap::new();
        vars.insert("userId".into(), "99".into());
        let mut warnings = Vec::new();
        let params = vec![
            KeyValue::new("id", "{{userId}}"),
            KeyValue::new("8080", "should_not_replace_port"),
            KeyValue::new("org", "acme"),
            KeyValue {
                name: "disabled".into(),
                value: "ignored".into(),
                enabled: false,
                description: None,
            },
        ];

        let out = substitute_path_params(
            "http://localhost:8080/orgs/{org}/users/:id/:disabled?tab=:id",
            &params,
            &vars,
            &mut warnings,
        );
        assert_eq!(
            out,
            "http://localhost:8080/orgs/acme/users/99/:disabled?tab=:id"
        );
    }
}
