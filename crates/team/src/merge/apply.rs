use super::tree::{folder_identity, request_identity};
use super::{ConflictResolution, FieldConflict, MergeItemKind, ThreeWayMerge};
use crate::error::{TeamError, TeamResult};
use cottonapi_core::{Collection, Environment, Folder, Item, Request};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

pub fn resolve_conflicts(
    merge: &ThreeWayMerge,
    resolutions: &[ConflictResolution],
) -> TeamResult<Collection> {
    if resolutions.len() != merge.conflicts.len() {
        return Err(merge_error(format!(
            "resolution count {} does not match conflict count {}",
            resolutions.len(),
            merge.conflicts.len()
        )));
    }

    let mut collection = merge.merged.clone();

    for (conflict, resolution) in merge.conflicts.iter().zip(resolutions) {
        if matches!(resolution, ConflictResolution::Ours) {
            continue;
        }

        if conflict.field == "*" {
            apply_modify_delete(&mut collection, conflict, resolution)?;
        } else {
            apply_field_resolution(&mut collection, conflict, resolution)?;
        }
    }

    Ok(collection)
}

fn apply_modify_delete(
    collection: &mut Collection,
    conflict: &FieldConflict,
    resolution: &ConflictResolution,
) -> TeamResult<()> {
    match resolution {
        ConflictResolution::Ours => Ok(()),
        ConflictResolution::Theirs => match conflict.theirs.as_deref() {
            Some(encoded) => restore_item(collection, conflict, encoded),
            None => remove_item(collection, conflict),
        },
        ConflictResolution::Both | ConflictResolution::Custom(_) => Err(merge_error(format!(
            "{} field *: only ours or theirs resolves modify/delete",
            item_label(conflict)
        ))),
    }
}

fn remove_item(collection: &mut Collection, conflict: &FieldConflict) -> TeamResult<()> {
    match conflict.item.kind {
        MergeItemKind::Collection => Err(merge_error(format!(
            "{}: collection cannot be removed",
            item_label(conflict)
        ))),
        MergeItemKind::Environment => {
            collection
                .environments
                .retain(|environment| environment.name != conflict.item.key);
            Ok(())
        }
        MergeItemKind::Folder => {
            let mut path = Vec::new();
            remove_folder(&mut collection.root, &conflict.item.key, &mut path);
            Ok(())
        }
        MergeItemKind::Request => {
            let mut path = Vec::new();
            remove_request(&mut collection.root, &conflict.item.key, &mut path);
            Ok(())
        }
    }
}

fn restore_item(
    collection: &mut Collection,
    conflict: &FieldConflict,
    encoded: &str,
) -> TeamResult<()> {
    match conflict.item.kind {
        MergeItemKind::Collection => Err(merge_error(format!(
            "{}: collection cannot be restored",
            item_label(conflict)
        ))),
        MergeItemKind::Request => {
            let request: Request = decode_item(conflict, encoded)?;
            let mut path = Vec::new();
            if find_request_mut(&mut collection.root, &conflict.item.key, &mut path).is_none() {
                collection.root.items.push(Item::Request(Box::new(request)));
            }
            Ok(())
        }
        MergeItemKind::Folder => {
            let mut folder: Folder = decode_item(conflict, encoded)?;
            folder.items.clear();
            let mut path = Vec::new();
            if find_folder_mut(&mut collection.root, &conflict.item.key, &mut path).is_none() {
                collection.root.items.push(Item::Folder(Box::new(folder)));
            }
            Ok(())
        }
        MergeItemKind::Environment => {
            let environment: Environment = decode_item(conflict, encoded)?;
            if !collection
                .environments
                .iter()
                .any(|existing| existing.name == conflict.item.key)
            {
                collection.environments.push(environment);
            }
            Ok(())
        }
    }
}

fn apply_field_resolution(
    collection: &mut Collection,
    conflict: &FieldConflict,
    resolution: &ConflictResolution,
) -> TeamResult<()> {
    let next = match resolution {
        ConflictResolution::Ours => return Ok(()),
        ConflictResolution::Theirs => decode_theirs(conflict)?,
        ConflictResolution::Both => Some(decode_both(conflict)?),
        ConflictResolution::Custom(raw) => Some(decode_json(conflict, raw)?),
    };

    apply_field(collection, conflict, next)
}

fn apply_field(
    collection: &mut Collection,
    conflict: &FieldConflict,
    next: Option<Value>,
) -> TeamResult<()> {
    match conflict.item.kind {
        MergeItemKind::Collection => apply_json_field(collection, conflict, next),
        MergeItemKind::Environment => {
            let position = collection
                .environments
                .iter()
                .position(|environment| environment.name == conflict.item.key)
                .ok_or_else(|| item_not_found(conflict))?;
            apply_json_field(&mut collection.environments[position], conflict, next)
        }
        MergeItemKind::Folder => {
            let mut path = Vec::new();
            let folder = find_folder_mut(&mut collection.root, &conflict.item.key, &mut path)
                .ok_or_else(|| item_not_found(conflict))?;
            apply_json_field(folder, conflict, next)
        }
        MergeItemKind::Request => {
            let mut path = Vec::new();
            let request = find_request_mut(&mut collection.root, &conflict.item.key, &mut path)
                .ok_or_else(|| item_not_found(conflict))?;
            apply_json_field(request, conflict, next)
        }
    }
}

fn apply_json_field<T>(
    target: &mut T,
    conflict: &FieldConflict,
    next: Option<Value>,
) -> TeamResult<()>
where
    T: Serialize + DeserializeOwned,
{
    if !is_known_field(conflict.item.kind, &conflict.field) {
        return Err(merge_error(format!(
            "{} field {}: unknown field",
            item_label(conflict),
            conflict.field
        )));
    }

    let mut encoded = serde_json::to_value(&*target).map_err(|error| {
        merge_error(format!(
            "{} field {}: {error}",
            item_label(conflict),
            conflict.field
        ))
    })?;
    set_json_field(&mut encoded, &conflict.field, next)?;
    let decoded: T = serde_json::from_value(encoded).map_err(|error| {
        merge_error(format!(
            "{} field {}: {error}",
            item_label(conflict),
            conflict.field
        ))
    })?;

    *target = decoded;
    Ok(())
}

fn set_json_field(value: &mut Value, field: &str, next: Option<Value>) -> TeamResult<()> {
    let object = value
        .as_object_mut()
        .ok_or_else(|| merge_error(format!("field {field}: item is not a json object")))?;

    match next {
        Some(next) => {
            object.insert(String::from(field), next);
        }
        None => {
            object.remove(field);
        }
    }

    Ok(())
}

fn is_known_field(kind: MergeItemKind, field: &str) -> bool {
    match kind {
        MergeItemKind::Collection => matches!(field, "name" | "version" | "format_version"),
        MergeItemKind::Folder => matches!(
            field,
            "id" | "name" | "headers" | "auth" | "variables" | "scripts" | "docs" | "seq"
        ),
        MergeItemKind::Request => matches!(
            field,
            "id" | "name"
                | "protocol"
                | "method"
                | "url"
                | "path_params"
                | "query"
                | "headers"
                | "body"
                | "auth"
                | "variables"
                | "post_response_variables"
                | "assertions"
                | "scripts"
                | "docs"
                | "settings"
                | "seq"
                | "tags"
                | "source"
        ),
        MergeItemKind::Environment => matches!(field, "name" | "variables"),
    }
}

fn decode_theirs(conflict: &FieldConflict) -> TeamResult<Option<Value>> {
    match &conflict.theirs {
        Some(encoded) => decode_json(conflict, encoded).map(Some),
        None => Ok(None),
    }
}

fn decode_json(conflict: &FieldConflict, encoded: &str) -> TeamResult<Value> {
    serde_json::from_str(encoded).map_err(|error| {
        merge_error(format!(
            "{} field {}: invalid json: {error}",
            item_label(conflict),
            conflict.field
        ))
    })
}

fn decode_both(conflict: &FieldConflict) -> TeamResult<Value> {
    let ours = decode_json_array(conflict, conflict.ours.as_deref())?;
    let theirs = decode_json_array(conflict, conflict.theirs.as_deref())?;
    let mut seen = BTreeSet::new();
    let mut merged = Vec::new();

    for item in ours.into_iter().chain(theirs) {
        let canonical = serde_json::to_string(&item).map_err(|error| {
            merge_error(format!(
                "{} field {}: {error}",
                item_label(conflict),
                conflict.field
            ))
        })?;
        if seen.insert(canonical) {
            merged.push(item);
        }
    }

    Ok(Value::Array(merged))
}

fn decode_json_array(conflict: &FieldConflict, encoded: Option<&str>) -> TeamResult<Vec<Value>> {
    let Some(encoded) = encoded else {
        return Err(both_requires_arrays(conflict));
    };

    match decode_json(conflict, encoded)? {
        Value::Array(items) => Ok(items),
        _ => Err(both_requires_arrays(conflict)),
    }
}

fn both_requires_arrays(conflict: &FieldConflict) -> TeamError {
    merge_error(format!(
        "{} field {}: both requires json arrays on both sides",
        item_label(conflict),
        conflict.field
    ))
}

fn decode_item<T>(conflict: &FieldConflict, encoded: &str) -> TeamResult<T>
where
    T: DeserializeOwned,
{
    serde_json::from_str(encoded).map_err(|error| {
        merge_error(format!(
            "{} field *: invalid item json: {error}",
            item_label(conflict)
        ))
    })
}

fn find_request_mut<'a>(
    root: &'a mut Folder,
    key: &str,
    path: &mut Vec<String>,
) -> Option<&'a mut Request> {
    for item in root.items.iter_mut() {
        match item {
            Item::Request(request) => {
                if request_identity(request, path) == key {
                    return Some(&mut **request);
                }
            }
            Item::Folder(folder) => {
                path.push(folder.name.clone());
                let found = find_request_mut(folder, key, path);
                path.pop();
                if found.is_some() {
                    return found;
                }
            }
        }
    }

    None
}

fn find_folder_mut<'a>(
    root: &'a mut Folder,
    key: &str,
    path: &mut Vec<String>,
) -> Option<&'a mut Folder> {
    if folder_identity(root, path) == key {
        return Some(root);
    }

    for item in root.items.iter_mut() {
        if let Item::Folder(folder) = item {
            path.push(folder.name.clone());
            let found = find_folder_mut(folder, key, path);
            path.pop();
            if found.is_some() {
                return found;
            }
        }
    }

    None
}

fn remove_request(folder: &mut Folder, key: &str, path: &mut Vec<String>) -> bool {
    let position = folder.items.iter().position(|item| match item {
        Item::Request(request) => request_identity(request, path) == key,
        Item::Folder(_) => false,
    });

    if let Some(position) = position {
        folder.items.remove(position);
        return true;
    }

    for item in folder.items.iter_mut() {
        if let Item::Folder(child) = item {
            path.push(child.name.clone());
            let removed = remove_request(child, key, path);
            path.pop();
            if removed {
                return true;
            }
        }
    }

    false
}

fn remove_folder(folder: &mut Folder, key: &str, path: &mut Vec<String>) -> bool {
    let position = folder.items.iter().position(|item| match item {
        Item::Folder(child) => {
            let mut child_path = path.clone();
            child_path.push(child.name.clone());
            folder_identity(child, &child_path) == key
        }
        Item::Request(_) => false,
    });

    if let Some(position) = position {
        folder.items.remove(position);
        return true;
    }

    for item in folder.items.iter_mut() {
        if let Item::Folder(child) = item {
            path.push(child.name.clone());
            let removed = remove_folder(child, key, path);
            path.pop();
            if removed {
                return true;
            }
        }
    }

    false
}

fn item_label(conflict: &FieldConflict) -> String {
    format!(
        "{} {}",
        item_kind_label(conflict.item.kind),
        conflict.item.key
    )
}

fn item_kind_label(kind: MergeItemKind) -> &'static str {
    match kind {
        MergeItemKind::Collection => "collection",
        MergeItemKind::Folder => "folder",
        MergeItemKind::Request => "request",
        MergeItemKind::Environment => "environment",
    }
}

fn item_not_found(conflict: &FieldConflict) -> TeamError {
    merge_error(format!("{}: item not found", item_label(conflict)))
}

fn merge_error(message: impl Into<String>) -> TeamError {
    TeamError::Merge(message.into())
}
