use super::{ConflictKind, FieldConflict, MergeItem};
use cottonapi_core::{Environment, Folder, Request};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MergeMode {
    ThreeWay,
    AddAdd,
}

pub(super) fn entry_mode(is_present_in_base: bool) -> MergeMode {
    if is_present_in_base {
        MergeMode::ThreeWay
    } else {
        MergeMode::AddAdd
    }
}

pub(super) fn merge_request_fields(
    item: &MergeItem,
    mode: MergeMode,
    base: Option<&Request>,
    ours: &Request,
    theirs: &Request,
    conflicts: &mut Vec<FieldConflict>,
) -> Request {
    let mut merger = FieldMerger::new(item, mode, conflicts);

    Request {
        id: merger.optional(
            "id",
            base.and_then(|entry| entry.id.as_ref()),
            ours.id.as_ref(),
            theirs.id.as_ref(),
        ),
        name: merger.value(
            "name",
            base.map(|entry| &entry.name),
            &ours.name,
            &theirs.name,
        ),
        protocol: merger.value(
            "protocol",
            base.map(|entry| &entry.protocol),
            &ours.protocol,
            &theirs.protocol,
        ),
        method: merger.value(
            "method",
            base.map(|entry| &entry.method),
            &ours.method,
            &theirs.method,
        ),
        url: merger.value("url", base.map(|entry| &entry.url), &ours.url, &theirs.url),
        path_params: merger.named_list(
            "path_params",
            base.map(|entry| entry.path_params.as_slice()),
            &ours.path_params,
            &theirs.path_params,
            &|entry| entry.name.clone(),
        ),
        query: merger.named_list(
            "query",
            base.map(|entry| entry.query.as_slice()),
            &ours.query,
            &theirs.query,
            &|entry| entry.name.clone(),
        ),
        headers: merger.named_list(
            "headers",
            base.map(|entry| entry.headers.as_slice()),
            &ours.headers,
            &theirs.headers,
            &|entry| entry.name.clone(),
        ),
        body: merger.value(
            "body",
            base.map(|entry| &entry.body),
            &ours.body,
            &theirs.body,
        ),
        auth: merger.value(
            "auth",
            base.map(|entry| &entry.auth),
            &ours.auth,
            &theirs.auth,
        ),
        variables: merger.named_list(
            "variables",
            base.map(|entry| entry.variables.as_slice()),
            &ours.variables,
            &theirs.variables,
            &|entry| entry.name.clone(),
        ),
        post_response_variables: merger.named_list(
            "post_response_variables",
            base.map(|entry| entry.post_response_variables.as_slice()),
            &ours.post_response_variables,
            &theirs.post_response_variables,
            &|entry| entry.name.clone(),
        ),
        assertions: merger.named_list(
            "assertions",
            base.map(|entry| entry.assertions.as_slice()),
            &ours.assertions,
            &theirs.assertions,
            &|entry| entry.expression.clone(),
        ),
        scripts: merger.value(
            "scripts",
            base.map(|entry| &entry.scripts),
            &ours.scripts,
            &theirs.scripts,
        ),
        docs: merger.optional(
            "docs",
            base.and_then(|entry| entry.docs.as_ref()),
            ours.docs.as_ref(),
            theirs.docs.as_ref(),
        ),
        settings: merger.settings(
            "settings",
            base.map(|entry| &entry.settings),
            &ours.settings,
            &theirs.settings,
        ),
        seq: merger.optional(
            "seq",
            base.and_then(|entry| entry.seq.as_ref()),
            ours.seq.as_ref(),
            theirs.seq.as_ref(),
        ),
        tags: merger.tags(
            "tags",
            base.map(|entry| entry.tags.as_slice()),
            &ours.tags,
            &theirs.tags,
        ),
        source: merger.optional(
            "source",
            base.and_then(|entry| entry.source.as_ref()),
            ours.source.as_ref(),
            theirs.source.as_ref(),
        ),
    }
}

pub(super) fn merge_folder_fields(
    item: &MergeItem,
    mode: MergeMode,
    base: Option<&Folder>,
    ours: &Folder,
    theirs: &Folder,
    conflicts: &mut Vec<FieldConflict>,
) -> Folder {
    let mut merger = FieldMerger::new(item, mode, conflicts);

    Folder {
        id: merger.optional(
            "id",
            base.and_then(|entry| entry.id.as_ref()),
            ours.id.as_ref(),
            theirs.id.as_ref(),
        ),
        name: merger.value(
            "name",
            base.map(|entry| &entry.name),
            &ours.name,
            &theirs.name,
        ),
        items: Vec::new(),
        headers: merger.named_list(
            "headers",
            base.map(|entry| entry.headers.as_slice()),
            &ours.headers,
            &theirs.headers,
            &|entry| entry.name.clone(),
        ),
        auth: merger.value(
            "auth",
            base.map(|entry| &entry.auth),
            &ours.auth,
            &theirs.auth,
        ),
        variables: merger.named_list(
            "variables",
            base.map(|entry| entry.variables.as_slice()),
            &ours.variables,
            &theirs.variables,
            &|entry| entry.name.clone(),
        ),
        scripts: merger.value(
            "scripts",
            base.map(|entry| &entry.scripts),
            &ours.scripts,
            &theirs.scripts,
        ),
        docs: merger.optional(
            "docs",
            base.and_then(|entry| entry.docs.as_ref()),
            ours.docs.as_ref(),
            theirs.docs.as_ref(),
        ),
        seq: merger.optional(
            "seq",
            base.and_then(|entry| entry.seq.as_ref()),
            ours.seq.as_ref(),
            theirs.seq.as_ref(),
        ),
    }
}

pub(super) fn merge_environment_fields(
    item: &MergeItem,
    mode: MergeMode,
    base: Option<&Environment>,
    ours: &Environment,
    theirs: &Environment,
    conflicts: &mut Vec<FieldConflict>,
) -> Environment {
    let mut merger = FieldMerger::new(item, mode, conflicts);

    Environment {
        name: merger.value(
            "name",
            base.map(|entry| &entry.name),
            &ours.name,
            &theirs.name,
        ),
        variables: merger.named_list(
            "variables",
            base.map(|entry| entry.variables.as_slice()),
            &ours.variables,
            &theirs.variables,
            &|entry| entry.name.clone(),
        ),
    }
}

pub(super) fn modify_delete_conflict(
    item: &MergeItem,
    base: String,
    ours: Option<String>,
    theirs: Option<String>,
) -> FieldConflict {
    FieldConflict {
        item: item.clone(),
        field: String::from("*"),
        kind: ConflictKind::ModifyDelete,
        base: Some(base),
        ours,
        theirs,
    }
}

pub(super) fn field_json<T: Serialize + ?Sized>(value: &T) -> String {
    match serde_json::to_string(value) {
        Ok(encoded) => encoded,
        Err(error) => format!("<serde error: {error}>"),
    }
}

fn push_conflict(
    conflicts: &mut Vec<FieldConflict>,
    item: &MergeItem,
    field: &str,
    kind: ConflictKind,
    base: Option<String>,
    ours: Option<String>,
    theirs: Option<String>,
) {
    conflicts.push(FieldConflict {
        item: item.clone(),
        field: field.to_string(),
        kind,
        base,
        ours,
        theirs,
    });
}

pub(super) fn merge_optional<T>(
    item: &MergeItem,
    field: &str,
    mode: MergeMode,
    base: Option<&T>,
    ours: Option<&T>,
    theirs: Option<&T>,
    conflicts: &mut Vec<FieldConflict>,
) -> Option<T>
where
    T: PartialEq + Clone + Serialize,
{
    let mut merger = FieldMerger::new(item, mode, conflicts);
    merger.optional(field, base, ours, theirs)
}

pub(super) fn merge_value<T>(
    item: &MergeItem,
    field: &str,
    mode: MergeMode,
    base: Option<&T>,
    ours: &T,
    theirs: &T,
    conflicts: &mut Vec<FieldConflict>,
) -> T
where
    T: PartialEq + Clone + Serialize,
{
    let mut merger = FieldMerger::new(item, mode, conflicts);
    merger.value(field, base, ours, theirs)
}

struct FieldMerger<'a> {
    item: &'a MergeItem,
    mode: MergeMode,
    conflicts: &'a mut Vec<FieldConflict>,
}

impl<'a> FieldMerger<'a> {
    fn new(item: &'a MergeItem, mode: MergeMode, conflicts: &'a mut Vec<FieldConflict>) -> Self {
        Self {
            item,
            mode,
            conflicts,
        }
    }

    fn optional<T>(
        &mut self,
        field: &str,
        base: Option<&T>,
        ours: Option<&T>,
        theirs: Option<&T>,
    ) -> Option<T>
    where
        T: PartialEq + Clone + Serialize,
    {
        if ours == theirs {
            return ours.cloned();
        }
        if self.mode == MergeMode::ThreeWay {
            if let Some(base) = base {
                if ours == Some(base) {
                    return theirs.cloned();
                }
                if theirs == Some(base) {
                    return ours.cloned();
                }
            }
        }
        self.push(field, base, ours, theirs);
        ours.cloned()
    }

    fn value<T>(&mut self, field: &str, base: Option<&T>, ours: &T, theirs: &T) -> T
    where
        T: PartialEq + Clone + Serialize,
    {
        match self.optional(field, base, Some(ours), Some(theirs)) {
            Some(merged) => merged,
            None => ours.clone(),
        }
    }

    fn named_list<T, K>(
        &mut self,
        field: &str,
        base: Option<&[T]>,
        ours: &[T],
        theirs: &[T],
        key_of: &K,
    ) -> Vec<T>
    where
        T: PartialEq + Clone + Serialize,
        K: Fn(&T) -> String,
    {
        if ours == theirs {
            return ours.to_vec();
        }
        if self.mode == MergeMode::ThreeWay {
            if let Some(base) = base {
                if ours == base {
                    return theirs.to_vec();
                }
                if theirs == base {
                    return ours.to_vec();
                }
                return self.merge_list_items(field, base, ours, theirs, key_of);
            }
        }
        self.push(field, base, Some(ours), Some(theirs));
        ours.to_vec()
    }

    fn merge_list_items<T, K>(
        &mut self,
        field: &str,
        base: &[T],
        ours: &[T],
        theirs: &[T],
        key_of: &K,
    ) -> Vec<T>
    where
        T: PartialEq + Clone + Serialize,
        K: Fn(&T) -> String,
    {
        let mut merged = Vec::new();
        let mut seen = BTreeSet::new();

        for our_item in ours {
            let key = key_of(our_item);
            if !seen.insert(key.clone()) {
                continue;
            }
            let base_item = find_by_key(base, key_of, &key);
            let their_item = find_by_key(theirs, key_of, &key);

            match their_item {
                Some(their_item) => {
                    if our_item == their_item {
                        merged.push(our_item.clone());
                    } else if let Some(base_item) = base_item {
                        if our_item == base_item {
                            merged.push(their_item.clone());
                        } else if their_item == base_item {
                            merged.push(our_item.clone());
                        } else {
                            return self.list_conflict(field, base, ours, theirs);
                        }
                    } else {
                        return self.list_conflict(field, base, ours, theirs);
                    }
                }
                None => {
                    let deleted_by_theirs =
                        matches!(base_item, Some(base_item) if our_item == base_item);
                    if !deleted_by_theirs {
                        merged.push(our_item.clone());
                    }
                }
            }
        }

        for their_item in theirs {
            let key = key_of(their_item);
            if !seen.insert(key.clone()) {
                continue;
            }
            let deleted_by_ours = matches!(find_by_key(base, key_of, &key), Some(base_item) if their_item == base_item);
            if !deleted_by_ours {
                merged.push(their_item.clone());
            }
        }

        merged
    }

    fn list_conflict<T>(&mut self, field: &str, base: &[T], ours: &[T], theirs: &[T]) -> Vec<T>
    where
        T: PartialEq + Clone + Serialize,
    {
        push_conflict(
            self.conflicts,
            self.item,
            field,
            ConflictKind::FieldValue,
            Some(field_json(base)),
            Some(field_json(ours)),
            Some(field_json(theirs)),
        );
        ours.to_vec()
    }

    fn tags(
        &mut self,
        _field: &str,
        base: Option<&[String]>,
        ours: &[String],
        theirs: &[String],
    ) -> Vec<String> {
        if ours == theirs {
            return ours.to_vec();
        }
        if self.mode == MergeMode::ThreeWay {
            if let Some(base) = base {
                if ours == base {
                    return theirs.to_vec();
                }
                if theirs == base {
                    return ours.to_vec();
                }
                let mut merged = ours.to_vec();
                for tag in theirs {
                    if !merged.contains(tag) {
                        merged.push(tag.clone());
                    }
                }
                merged.retain(|tag| {
                    !(base.contains(tag) && (!ours.contains(tag) || !theirs.contains(tag)))
                });
                return merged;
            }
        }
        let mut merged = ours.to_vec();
        for tag in theirs {
            if !merged.contains(tag) {
                merged.push(tag.clone());
            }
        }
        merged
    }

    fn settings(
        &mut self,
        field: &str,
        base: Option<&BTreeMap<String, String>>,
        ours: &BTreeMap<String, String>,
        theirs: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String> {
        if ours == theirs {
            return ours.clone();
        }
        if self.mode == MergeMode::AddAdd {
            self.push(field, None, Some(ours), Some(theirs));
            return ours.clone();
        }
        let Some(base) = base else {
            return ours.clone();
        };
        if ours == base {
            return theirs.clone();
        }
        if theirs == base {
            return ours.clone();
        }

        let mut merged = BTreeMap::new();
        let keys: BTreeSet<&String> = base
            .keys()
            .chain(ours.keys())
            .chain(theirs.keys())
            .collect();

        for key in keys {
            let base_value = base.get(key);
            let our_value = ours.get(key);
            let their_value = theirs.get(key);

            if our_value == their_value {
                if let Some(value) = our_value {
                    merged.insert(key.clone(), value.clone());
                }
            } else if our_value == base_value {
                if let Some(value) = their_value {
                    merged.insert(key.clone(), value.clone());
                }
            } else if their_value == base_value {
                if let Some(value) = our_value {
                    merged.insert(key.clone(), value.clone());
                }
            } else {
                push_conflict(
                    self.conflicts,
                    self.item,
                    field,
                    ConflictKind::FieldValue,
                    Some(field_json(base)),
                    Some(field_json(ours)),
                    Some(field_json(theirs)),
                );
                return ours.clone();
            }
        }

        merged
    }

    fn push<T>(&mut self, field: &str, base: Option<&T>, ours: Option<&T>, theirs: Option<&T>)
    where
        T: Serialize + ?Sized,
    {
        push_conflict(
            self.conflicts,
            self.item,
            field,
            self.conflict_kind(),
            base.map(field_json),
            ours.map(field_json),
            theirs.map(field_json),
        );
    }

    fn conflict_kind(&self) -> ConflictKind {
        match self.mode {
            MergeMode::ThreeWay => ConflictKind::FieldValue,
            MergeMode::AddAdd => ConflictKind::AddAdd,
        }
    }
}

fn find_by_key<'a, T, K>(items: &'a [T], key_of: &K, key: &str) -> Option<&'a T>
where
    K: Fn(&T) -> String,
{
    items.iter().find(|item| key_of(item) == key)
}
