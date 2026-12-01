use std::path::PathBuf;

use super::TypeIndex;
use crate::go_syntax::GoSource;

fn source(text: &str) -> GoSource {
    GoSource {
        relative: String::from("types.go"),
        dir: PathBuf::from("/repo"),
        raw: text.to_string(),
        stripped: text.to_string(),
    }
}

#[test]
fn builds_json_skeleton_from_struct_tags() {
    let index = TypeIndex::build(&[source(
        r#"
package demo

type Request struct {
    MerchantID string `json:"merchant_id" binding:"required"`
    Amount     float64 `json:"amount"`
    Items      []Item `json:"items"`
    Ignored    string `json:"-"`
    Embedded
}

type Item struct {
    Name string `json:"name"`
    Qty  int    `json:"qty"`
}

type Embedded struct {
    Trace string `json:"trace"`
}
"#,
    )]);

    let value = index
        .json_skeleton("Request", &PathBuf::from("/repo"))
        .expect("skeleton");

    assert_eq!(value["merchant_id"], "");
    assert_eq!(value["amount"], 0);
    assert_eq!(value["items"][0]["name"], "");
    assert_eq!(value["items"][0]["qty"], 0);
    assert_eq!(value["trace"], "");
    assert!(value.get("Ignored").is_none());
}

#[test]
fn reads_form_and_uri_tags_with_required_flags() {
    let index = TypeIndex::build(&[source(
        r#"
package demo

type Query struct {
    Branch string `form:"branch" validate:"required"`
    Region string `form:"region"`
    Code   string `uri:"code_branch" binding:"required"`
}
"#,
    )]);

    let fields = index.form_fields("Query", &PathBuf::from("/repo"));
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[0].form_name.as_deref(), Some("branch"));
    assert!(fields[0].required);
    assert_eq!(fields[1].form_name.as_deref(), Some("region"));
    assert!(!fields[1].required);
    assert_eq!(fields[2].uri_name.as_deref(), Some("code_branch"));
    assert!(fields[2].required);
}

#[test]
fn indexes_methods_and_plain_functions() {
    let index = TypeIndex::build(&[source(
        r#"
package demo

func (delivery *Delivery) GetImage(ctx *gin.Context) {
    mid := ctx.Query("mid")
}

func Plain() {}
"#,
    )]);

    let dir = PathBuf::from("/repo");
    assert!(index.function("GetImage", &dir).is_some());
    assert!(index.function("Plain", &dir).is_some());
}
