use crate::lexer::RawBlock;
use crate::pairs::{parse_pairs, value_of};
use cottonapi_core::{Auth, AwsV4, EdgeGrid, OAuth1, OAuth2, Wsse};

pub(crate) fn build_auth(blocks: &[RawBlock]) -> Auth {
    let explicit_mode = blocks
        .iter()
        .find(|block| block.name == "auth")
        .and_then(|block| value_of(&parse_pairs(&block.body), "mode"));

    let typed = blocks
        .iter()
        .find(|block| block.name.starts_with("auth:"))
        .map(|block| {
            (
                block.name.trim_start_matches("auth:").to_string(),
                parse_pairs(&block.body),
            )
        });

    let Some((kind, pairs)) = typed else {
        return match explicit_mode.unwrap_or_else(|| "none".to_string()).as_str() {
            "inherit" => Auth::Inherit,
            _ => Auth::None,
        };
    };

    match kind.as_str() {
        "bearer" => Auth::Bearer {
            token: value_of(&pairs, "token").unwrap_or_default(),
        },
        "basic" => Auth::Basic {
            username: value_of(&pairs, "username").unwrap_or_default(),
            password: value_of(&pairs, "password").unwrap_or_default(),
        },
        "digest" => Auth::Digest {
            username: value_of(&pairs, "username").unwrap_or_default(),
            password: value_of(&pairs, "password").unwrap_or_default(),
        },
        "ntlm" => Auth::Ntlm {
            username: value_of(&pairs, "username").unwrap_or_default(),
            password: value_of(&pairs, "password").unwrap_or_default(),
            domain: value_of(&pairs, "domain"),
        },
        "apikey" => Auth::ApiKey {
            key: value_of(&pairs, "key").unwrap_or_default(),
            value: value_of(&pairs, "value").unwrap_or_default(),
            placement: match value_of(&pairs, "placement").as_deref() {
                Some("query") => cottonapi_core::ApiKeyPlacement::Query,
                _ => cottonapi_core::ApiKeyPlacement::Header,
            },
        },
        "awsv4" => Auth::AwsV4(AwsV4 {
            access_key_id: value_of(&pairs, "accessKeyId"),
            secret_access_key: value_of(&pairs, "secretAccessKey"),
            session_token: value_of(&pairs, "sessionToken"),
            service: value_of(&pairs, "service"),
            region: value_of(&pairs, "region"),
            profile_name: value_of(&pairs, "profileName"),
        }),
        "wsse" => Auth::Wsse(Wsse {
            username: value_of(&pairs, "username"),
            password: value_of(&pairs, "password"),
        }),
        "oauth1" => Auth::OAuth1(OAuth1 {
            consumer_key: value_of(&pairs, "consumerKey"),
            consumer_secret: value_of(&pairs, "consumerSecret"),
            access_token: value_of(&pairs, "accessToken"),
            token_secret: value_of(&pairs, "tokenSecret"),
            signature_method: value_of(&pairs, "signatureMethod"),
            timestamp: value_of(&pairs, "timestamp"),
            nonce: value_of(&pairs, "nonce"),
            version: value_of(&pairs, "version"),
            realm: value_of(&pairs, "realm"),
        }),
        "oauth2" => Auth::OAuth2(OAuth2 {
            grant_type: value_of(&pairs, "grant_type"),
            callback_url: value_of(&pairs, "callback_url"),
            authorization_url: value_of(&pairs, "authorization_url"),
            access_token_url: value_of(&pairs, "access_token_url"),
            refresh_token_url: value_of(&pairs, "refresh_token_url"),
            client_id: value_of(&pairs, "client_id"),
            client_secret: value_of(&pairs, "client_secret"),
            scope: value_of(&pairs, "scope"),
            state: value_of(&pairs, "state"),
            pkce: value_of(&pairs, "pkce").and_then(|value| value.parse().ok()),
            credentials_placement: value_of(&pairs, "credentials_placement"),
            credentials_id: value_of(&pairs, "credentials_id"),
            token_source: value_of(&pairs, "token_source"),
            token_placement: value_of(&pairs, "token_placement"),
            token_header_prefix: value_of(&pairs, "token_header_prefix"),
            auto_fetch_token: value_of(&pairs, "auto_fetch_token")
                .and_then(|value| value.parse().ok()),
            auto_refresh_token: value_of(&pairs, "auto_refresh_token")
                .and_then(|value| value.parse().ok()),
        }),
        "edgegrid" => Auth::EdgeGrid(EdgeGrid {
            access_token: value_of(&pairs, "accessToken"),
            client_token: value_of(&pairs, "clientToken"),
            client_secret: value_of(&pairs, "clientSecret"),
            base_url: value_of(&pairs, "baseUrl"),
        }),
        "inherit" => Auth::Inherit,
        _ => Auth::None,
    }
}
