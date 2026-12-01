use super::{endpoint_prefix, group_by_endpoint_prefix, request_identity};
use cottonapi_core::{Item, Method, Request};

fn request(url: &str) -> Request {
    Request::new(url.to_string(), Method::new("GET"), url.to_string())
}

fn folder_names(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Folder(folder) => Some(folder.name.as_str()),
            Item::Request(_) => None,
        })
        .collect()
}

#[test]
fn strips_templates_api_and_version_prefixes() {
    assert_eq!(
        endpoint_prefix("{{arctic_url}}/api/v1/image-qris/get-image").as_deref(),
        Some("image-qris")
    );
    assert_eq!(
        endpoint_prefix("{{atlas_url}}/v1/mcc/list").as_deref(),
        Some("mcc")
    );
    assert_eq!(
        endpoint_prefix("https://api.example.com/api/v2/user/list").as_deref(),
        Some("user")
    );
    assert_eq!(
        endpoint_prefix("{{mms_api_url}}/mms/v1/orders").as_deref(),
        Some("mms")
    );
}

#[test]
fn preserves_endpoint_segment_casing() {
    assert_eq!(
        endpoint_prefix("{{atlantis_url}}/Branch/get-channel").as_deref(),
        Some("Branch")
    );
    assert_eq!(
        endpoint_prefix("{{atlantis_url}}/User Module/assign").as_deref(),
        Some("User Module")
    );
    assert_eq!(
        endpoint_prefix("{{atlantis_url}}/MCC/mcc-qris").as_deref(),
        Some("MCC")
    );
}

#[test]
fn compares_requests_across_base_urls_and_parameter_names() {
    assert_eq!(
        request_identity("get", "{{arctic_url}}/api/v1/users/:id?page=1"),
        request_identity("GET", "https://api.example.com/api/v1/users/{user_id}/")
    );
    assert_eq!(
        request_identity("POST", "/api/v1/merchant"),
        "POST /api/v1/merchant"
    );
    assert_ne!(
        request_identity("GET", "/api/v1/users"),
        request_identity("POST", "/api/v1/users")
    );
}

#[test]
fn leaves_root_level_endpoints_ungrouped() {
    assert_eq!(endpoint_prefix("{{url}}/openapi.json"), None);
    assert_eq!(endpoint_prefix("{{url}}/api/v1"), None);
    assert_eq!(endpoint_prefix("{{url}}/api/v1?page=1"), None);
    assert_eq!(endpoint_prefix("{{url}}/"), None);
    assert_eq!(endpoint_prefix("https://api.example.com"), None);
}

#[test]
fn prefers_route_tags_over_url_prefixes() {
    let mut tagged = request("{{url}}/api/v1/get-channel");
    tagged.tags.push(String::from("Branch"));

    let items = group_by_endpoint_prefix(vec![
        tagged,
        request("{{url}}/api/v1/merchant/register"),
    ]);

    assert_eq!(folder_names(&items), vec!["Branch", "merchant"]);
}

#[test]
fn groups_requests_and_keeps_root_level_endpoints() {
    let items = group_by_endpoint_prefix(vec![
        request("{{url}}/api/v1/merchant/register"),
        request("{{url}}/api/v1/image-qris/get-image"),
        request("{{url}}/api/v1/merchant/list"),
        request("{{url}}/openapi.json"),
    ]);

    assert_eq!(folder_names(&items), vec!["image-qris", "merchant"]);
    match &items[0] {
        Item::Folder(folder) => assert_eq!(folder.request_count(), 1),
        _ => panic!("expected a folder"),
    }
    match &items[1] {
        Item::Folder(folder) => assert_eq!(folder.request_count(), 2),
        _ => panic!("expected a folder"),
    }
    assert!(matches!(items[2], Item::Request(_)));
}
