use crate::schema::{scalar_to_string, Attribute, Auth as PostmanAuth};
use cottonapi_core::{ApiKeyPlacement, Auth, AwsV4, OAuth1, OAuth2};

pub fn map_auth(auth: Option<&PostmanAuth>, warnings: &mut Vec<String>) -> Auth {
    let Some(auth) = auth else {
        return Auth::None;
    };

    let kind = auth.kind.as_deref().unwrap_or("noauth");
    match kind {
        "noauth" | "none" => Auth::None,
        "inherit" => Auth::Inherit,
        "bearer" => Auth::Bearer {
            token: attribute(&auth.bearer, "token").unwrap_or_default(),
        },
        "basic" => Auth::Basic {
            username: attribute(&auth.basic, "username").unwrap_or_default(),
            password: attribute(&auth.basic, "password").unwrap_or_default(),
        },
        "digest" => Auth::Digest {
            username: attribute(&auth.digest, "username").unwrap_or_default(),
            password: attribute(&auth.digest, "password").unwrap_or_default(),
        },
        "ntlm" => Auth::Ntlm {
            username: attribute(&auth.ntlm, "username").unwrap_or_default(),
            password: attribute(&auth.ntlm, "password").unwrap_or_default(),
            domain: attribute(&auth.ntlm, "domain"),
        },
        "apikey" => Auth::ApiKey {
            key: attribute(&auth.apikey, "key").unwrap_or_default(),
            value: attribute(&auth.apikey, "value").unwrap_or_default(),
            placement: match attribute(&auth.apikey, "in").as_deref() {
                Some("query") => ApiKeyPlacement::Query,
                _ => ApiKeyPlacement::Header,
            },
        },
        "awsv4" => Auth::AwsV4(AwsV4 {
            access_key_id: attribute(&auth.awsv4, "accessKey"),
            secret_access_key: attribute(&auth.awsv4, "secretKey"),
            session_token: attribute(&auth.awsv4, "sessionToken"),
            service: attribute(&auth.awsv4, "service"),
            region: attribute(&auth.awsv4, "region"),
            profile_name: attribute(&auth.awsv4, "profileName"),
        }),
        "oauth1" => Auth::OAuth1(OAuth1 {
            consumer_key: attribute(&auth.oauth1, "consumerKey"),
            consumer_secret: attribute(&auth.oauth1, "consumerSecret"),
            access_token: attribute(&auth.oauth1, "token"),
            token_secret: attribute(&auth.oauth1, "tokenSecret"),
            signature_method: attribute(&auth.oauth1, "signatureMethod"),
            timestamp: attribute(&auth.oauth1, "timestamp"),
            nonce: attribute(&auth.oauth1, "nonce"),
            version: attribute(&auth.oauth1, "version"),
            realm: attribute(&auth.oauth1, "realm"),
        }),
        "oauth2" => Auth::OAuth2(OAuth2 {
            grant_type: attribute(&auth.oauth2, "grant_type"),
            callback_url: attribute(&auth.oauth2, "redirect_uri"),
            authorization_url: attribute(&auth.oauth2, "authUrl"),
            access_token_url: attribute(&auth.oauth2, "accessTokenUrl"),
            refresh_token_url: attribute(&auth.oauth2, "refreshTokenUrl"),
            client_id: attribute(&auth.oauth2, "clientId"),
            client_secret: attribute(&auth.oauth2, "clientSecret"),
            scope: attribute(&auth.oauth2, "scope"),
            state: attribute(&auth.oauth2, "state"),
            pkce: attribute(&auth.oauth2, "pkce").map(|value| value == "true"),
            credentials_placement: attribute(&auth.oauth2, "client_authentication"),
            credentials_id: None,
            token_source: attribute(&auth.oauth2, "accessToken"),
            token_placement: attribute(&auth.oauth2, "addTokenTo"),
            token_header_prefix: attribute(&auth.oauth2, "tokenName"),
            auto_fetch_token: None,
            auto_refresh_token: None,
        }),
        other => {
            warnings.push(format!("unsupported auth type `{other}`"));
            Auth::None
        }
    }
}

fn attribute(attributes: &[Attribute], key: &str) -> Option<String> {
    attributes
        .iter()
        .find(|attribute| attribute.key == key)
        .and_then(|attribute| attribute.value.as_ref())
        .and_then(scalar_to_string)
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::map_auth;
    use crate::schema::Auth as PostmanAuth;
    use cottonapi_core::{ApiKeyPlacement, Auth};

    fn parse(value: serde_json::Value) -> PostmanAuth {
        serde_json::from_value(value).expect("auth")
    }

    #[test]
    fn maps_bearer_token() {
        let auth = parse(serde_json::json!({
            "type": "bearer",
            "bearer": [{ "key": "token", "value": "abc" }]
        }));
        let mut warnings = Vec::new();
        assert_eq!(
            map_auth(Some(&auth), &mut warnings),
            Auth::Bearer {
                token: "abc".into()
            }
        );
    }

    #[test]
    fn maps_api_key_placement() {
        let auth = parse(serde_json::json!({
            "type": "apikey",
            "apikey": [
                { "key": "key", "value": "X-Key" },
                { "key": "value", "value": "secret" },
                { "key": "in", "value": "query" }
            ]
        }));
        let mut warnings = Vec::new();
        let mapped = map_auth(Some(&auth), &mut warnings);
        let Auth::ApiKey { placement, key, .. } = mapped else {
            panic!("expected apikey");
        };
        assert_eq!(key, "X-Key");
        assert_eq!(placement, ApiKeyPlacement::Query);
    }

    #[test]
    fn maps_oauth2_fields() {
        let auth = parse(serde_json::json!({
            "type": "oauth2",
            "oauth2": [
                { "key": "grant_type", "value": "authorization_code" },
                { "key": "authUrl", "value": "https://auth.dev/authorize" },
                { "key": "clientId", "value": "id" }
            ]
        }));
        let mut warnings = Vec::new();
        let Auth::OAuth2(oauth2) = map_auth(Some(&auth), &mut warnings) else {
            panic!("expected oauth2");
        };
        assert_eq!(oauth2.grant_type.as_deref(), Some("authorization_code"));
        assert_eq!(oauth2.client_id.as_deref(), Some("id"));
    }

    #[test]
    fn warns_on_unsupported_auth() {
        let auth = parse(serde_json::json!({ "type": "hawk" }));
        let mut warnings = Vec::new();
        assert!(map_auth(Some(&auth), &mut warnings).is_none());
        assert_eq!(warnings.len(), 1);
    }
}
