use crate::interpolate::{interpolate, push_warning_once};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use cottonapi_core::{ApiKeyPlacement, Auth};
use std::collections::BTreeMap;

pub(crate) fn apply_auth(
    auth: &Auth,
    variables: &BTreeMap<String, String>,
    headers: &mut Vec<(String, String)>,
    query_params: &mut Vec<(String, String)>,
    warnings: &mut Vec<String>,
) {
    match auth {
        Auth::None | Auth::Inherit => {}
        Auth::Bearer { token } => {
            if !has_header(headers, "authorization") {
                let token = interpolate(token, variables, warnings);
                headers.push(("Authorization".to_string(), format!("Bearer {token}")));
            }
        }
        Auth::Basic { username, password } => {
            if !has_header(headers, "authorization") {
                let username = interpolate(username, variables, warnings);
                let password = interpolate(password, variables, warnings);
                let encoded = STANDARD.encode(format!("{username}:{password}"));
                headers.push(("Authorization".to_string(), format!("Basic {encoded}")));
            }
        }
        Auth::ApiKey {
            key,
            value,
            placement,
        } => {
            let key = interpolate(key, variables, warnings);
            let value = interpolate(value, variables, warnings);
            if key.is_empty() {
                return;
            }
            match placement {
                ApiKeyPlacement::Header => {
                    if !has_header(headers, &key) {
                        headers.push((key, value));
                    }
                }
                ApiKeyPlacement::Query => {
                    query_params.push((key, value));
                }
            }
        }
        other => {
            push_warning_once(
                warnings,
                format!("auth type `{}` is not supported for execution", other.label()),
            );
        }
    }
}

pub(crate) fn has_header(headers: &[(String, String)], target: &str) -> bool {
    headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(target))
}

#[cfg(test)]
mod tests {
    use super::apply_auth;
    use cottonapi_core::{ApiKeyPlacement, Auth, OAuth2};
    use std::collections::BTreeMap;

    #[test]
    fn applies_bearer_unless_authorization_header_exists() {
        let vars = BTreeMap::from([("tok".into(), "secret".into())]);
        let mut headers = Vec::new();
        let mut query = Vec::new();
        let mut warnings = Vec::new();

        apply_auth(
            &Auth::Bearer {
                token: "{{tok}}".into(),
            },
            &vars,
            &mut headers,
            &mut query,
            &mut warnings,
        );
        assert_eq!(
            headers,
            vec![("Authorization".into(), "Bearer secret".into())]
        );

        let mut existing = vec![("authorization".into(), "Custom xyz".into())];
        apply_auth(
            &Auth::Bearer {
                token: "ignored".into(),
            },
            &vars,
            &mut existing,
            &mut query,
            &mut warnings,
        );
        assert_eq!(existing, vec![("authorization".into(), "Custom xyz".into())]);
    }

    #[test]
    fn applies_basic_and_api_key_auth() {
        let vars = BTreeMap::new();
        let mut headers = Vec::new();
        let mut query = Vec::new();
        let mut warnings = Vec::new();

        apply_auth(
            &Auth::Basic {
                username: "alice".into(),
                password: "pw".into(),
            },
            &vars,
            &mut headers,
            &mut query,
            &mut warnings,
        );
        assert_eq!(
            headers,
            vec![("Authorization".into(), "Basic YWxpY2U6cHc=".into())]
        );

        apply_auth(
            &Auth::ApiKey {
                key: "X-Api-Key".into(),
                value: "k1".into(),
                placement: ApiKeyPlacement::Header,
            },
            &vars,
            &mut headers,
            &mut query,
            &mut warnings,
        );
        assert_eq!(headers[1], ("X-Api-Key".into(), "k1".into()));

        apply_auth(
            &Auth::ApiKey {
                key: "api_key".into(),
                value: "q1".into(),
                placement: ApiKeyPlacement::Query,
            },
            &vars,
            &mut headers,
            &mut query,
            &mut warnings,
        );
        assert_eq!(query, vec![("api_key".into(), "q1".into())]);
    }

    #[test]
    fn warns_on_unsupported_auth_without_panicking() {
        let vars = BTreeMap::new();
        let mut headers = Vec::new();
        let mut query = Vec::new();
        let mut warnings = Vec::new();

        apply_auth(
            &Auth::OAuth2(OAuth2::default()),
            &vars,
            &mut headers,
            &mut query,
            &mut warnings,
        );
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("oauth2"));
    }
}
