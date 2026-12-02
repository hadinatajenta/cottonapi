use std::path::Path;

use cottonapi_core::{Collection, Folder, Item, Request, Variable};
use cottonapi_engine::ExecutionContext;
use cottonapi_team::resolve::resolve_collection;
use cottonapi_team::secrets::{
    clear_secret_values, collect_secret_requirements, load_local_overrides, local_overrides_path,
    LayeredStore, SecretEntry, SecretScope, SecretStore,
};
use eframe::egui;

use crate::state::{CollectionEntry, RequestTabState, ToastTone, WorkspaceState};
use crate::theme::Palette;
use crate::ui_kit::{caption, field_label, icon, primary_button, secondary_button};

pub fn resolved_with_store(
    entry: &CollectionEntry,
    active_env: Option<&str>,
    store: &dyn SecretStore,
) -> Result<Collection, String> {
    let Some(repository) = repository(entry) else {
        return Ok(entry.collection.clone());
    };

    let overrides = load_local_overrides(&local_overrides_path(repository))
        .map_err(|error| format!("secret resolution failed: {error}"))?;
    let resolved = resolve_collection(
        &entry.collection,
        active_env,
        store,
        &overrides,
        &collection_id(entry),
    )
    .map_err(|error| format!("secret resolution failed: {error}"))?;

    Ok(resolved.collection)
}

pub fn resolved_for_entry(
    entry: &CollectionEntry,
    active_env: Option<&str>,
) -> Result<Collection, String> {
    match repository(entry) {
        Some(repository) => {
            let store = LayeredStore::open(repository);
            resolved_with_store(entry, active_env, &store)
        }
        None => Ok(entry.collection.clone()),
    }
}

pub fn request_and_context_for_tab(
    state: &WorkspaceState,
    tab: &RequestTabState,
) -> Result<(Request, ExecutionContext), String> {
    let Some(reference) = &tab.source else {
        return Ok((tab.request.clone(), state.execution_context_for_tab(tab)));
    };
    let Some(entry) = state.collections.get(reference.collection_idx) else {
        return Ok((tab.request.clone(), state.execution_context_for_tab(tab)));
    };
    if repository(entry).is_none() {
        return Ok((tab.request.clone(), state.execution_context_for_tab(tab)));
    }

    let resolved = resolved_for_entry(entry, state.active_env.as_deref())?;
    let resolved_request = request_at_path(&resolved.root, &reference.path);
    let request = merge_request_with_resolved(&tab.request, resolved_request);

    let ancestor_path = &reference.path[..reference.path.len().saturating_sub(1)];
    let ancestors = collect_folder_ancestors(&resolved.root, ancestor_path);
    let context = ExecutionContext::from_collection_path(
        &resolved,
        &ancestors,
        state.active_env.as_deref(),
    );

    Ok((request, context))
}

pub fn collection_for_run(
    entry: &CollectionEntry,
    active_env: Option<&str>,
) -> Result<Collection, String> {
    resolved_for_entry(entry, active_env)
}

fn repository(entry: &CollectionEntry) -> Option<&Path> {
    if entry.source_kind != "team" {
        return None;
    }

    entry
        .source_path
        .as_deref()
        .filter(|path| !path.as_os_str().is_empty())
}

fn collection_id(entry: &CollectionEntry) -> String {
    match entry.collection.root.id.as_deref() {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => entry.id.clone(),
    }
}

fn collect_folder_ancestors<'a>(root: &'a Folder, path: &[usize]) -> Vec<&'a Folder> {
    let mut ancestors = Vec::with_capacity(path.len());
    let mut current = root;

    for &index in path {
        let Some(Item::Folder(folder)) = current.items.get(index) else {
            break;
        };
        ancestors.push(folder.as_ref());
        current = folder;
    }

    ancestors
}

fn request_at_path<'a>(root: &'a Folder, path: &[usize]) -> Option<&'a Request> {
    let (&item_index, parent_path) = path.split_last()?;
    let mut current = root;

    for &index in parent_path {
        let Some(Item::Folder(folder)) = current.items.get(index) else {
            return None;
        };
        current = folder;
    }

    match current.items.get(item_index)? {
        Item::Request(request) => Some(request),
        Item::Folder(_) => None,
    }
}

fn merge_request_with_resolved(tab_request: &Request, resolved: Option<&Request>) -> Request {
    let mut request = tab_request.clone();

    if let Some(resolved) = resolved {
        request.variables = merge_variable_list(&request.variables, &resolved.variables);
        request.post_response_variables = merge_variable_list(
            &request.post_response_variables,
            &resolved.post_response_variables,
        );
    }

    request
}

fn merge_variable_list(tab_vars: &[Variable], resolved_vars: &[Variable]) -> Vec<Variable> {
    let mut merged = tab_vars.to_vec();

    for resolved_var in resolved_vars {
        if let Some(existing) = merged.iter_mut().find(|var| var.name == resolved_var.name) {
            if existing.secret || resolved_var.secret || existing.value.is_empty() {
                existing.value = resolved_var.value.clone();
            }
        } else {
            merged.push(resolved_var.clone());
        }
    }

    merged
}

#[derive(Clone, Default)]
struct SecretFormState {
    open: bool,
    collection_idx: usize,
    values: Vec<String>,
    error: Option<String>,
}

pub fn open_form(ctx: &egui::Context, collection_idx: usize, state: &mut WorkspaceState) {
    let Some(entry) = state.collections.get(collection_idx) else {
        state.set_toast(ToastTone::Error, "Collection not found");
        return;
    };

    if repository(entry).is_none() {
        state.set_toast(
            ToastTone::Error,
            "Fill required secrets is only available for team collections with a source folder",
        );
        return;
    }

    let values = collect_secret_requirements(&entry.collection)
        .into_iter()
        .map(|requirement| requirement.value)
        .collect();

    let form = SecretFormState {
        open: true,
        collection_idx,
        values,
        error: None,
    };
    ctx.data_mut(|data| data.insert_temp(form_state_id(), form));
}

pub fn render_form(ctx: &egui::Context, palette: Palette, state: &mut WorkspaceState) {
    let Some(mut form) = ctx.data_mut(|data| data.get_temp::<SecretFormState>(form_state_id()))
    else {
        return;
    };
    if !form.open {
        return;
    }

    let Some(requirements) = requirements_for(state, form.collection_idx) else {
        form.open = false;
        ctx.data_mut(|data| data.insert_temp(form_state_id(), form));
        return;
    };

    if form.values.len() != requirements.len() {
        form.values.resize(requirements.len(), String::new());
    }

    let mut is_cancelled = false;
    let mut is_save_requested = false;

    egui::Window::new("Fill required secrets")
        .id(egui::Id::new("team_secret_requirements_window"))
        .resizable(false)
        .collapsible(false)
        .default_width(460.0)
        .show(ctx, |ui| {
            caption(
                ui,
                palette,
                "Values are stored in this device's Keychain and are never shared.",
            );
            ui.add_space(8.0);

            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    let mut current_scope: Option<&SecretScope> = None;
                    for (index, requirement) in requirements.iter().enumerate() {
                        if current_scope != Some(&requirement.key.scope) {
                            if current_scope.is_some() {
                                ui.add_space(8.0);
                            }
                            let scope_text = scope_label(&requirement.key.scope);
                            field_label(ui, palette, &scope_text);
                            current_scope = Some(&requirement.key.scope);
                        }

                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [180.0, 22.0],
                                egui::Label::new(
                                    egui::RichText::new(&requirement.key.name)
                                        .size(12.5)
                                        .color(palette.text_primary),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut form.values[index])
                                    .id_salt(("team_secret_value", index))
                                    .password(true)
                                    .desired_width(ui.available_width()),
                            );
                        });
                    }
                });

            if let Some(error) = &form.error {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(error).size(12.0).color(palette.danger));
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if primary_button(ui, palette, icon::CHECK, "Save", true).clicked() {
                    is_save_requested = true;
                }
                if secondary_button(ui, palette, icon::X, "Cancel", true).clicked() {
                    is_cancelled = true;
                }
            });
        });

    if is_cancelled {
        form.open = false;
    }

    if is_save_requested {
        let save_result = match state.collections.get(form.collection_idx) {
            Some(entry) => save_secret_values(entry, &requirements, &form.values),
            None => Err(String::from("Collection not found")),
        };

        match save_result {
            Ok(saved_count) => {
                form.open = false;
                form.error = None;
                if let Some(entry) = state.collections.get_mut(form.collection_idx) {
                    clear_secret_values(&mut entry.collection);
                }
                state.set_toast(
                    ToastTone::Success,
                    format!("Saved {saved_count} secret values"),
                );
            }
            Err(message) => {
                form.error = Some(message);
            }
        }
    }

    ctx.data_mut(|data| data.insert_temp(form_state_id(), form));
}

fn requirements_for(state: &WorkspaceState, collection_idx: usize) -> Option<Vec<SecretEntry>> {
    state
        .collections
        .get(collection_idx)
        .map(|entry| collect_secret_requirements(&entry.collection))
}

fn save_secret_values(
    entry: &CollectionEntry,
    requirements: &[SecretEntry],
    values: &[String],
) -> Result<usize, String> {
    let Some(repository) = repository(entry) else {
        return Err(String::from(
            "Only team collections with a source folder can store secrets",
        ));
    };

    let store = LayeredStore::open(repository);
    let collection_id = collection_id(entry);
    let mut saved_count = 0;

    for (requirement, value) in requirements.iter().zip(values) {
        if value.is_empty() {
            continue;
        }

        store
            .set(&collection_id, &requirement.key, value)
            .map_err(|error| format!("Could not save `{}`: {error}", requirement.key.name))?;
        saved_count += 1;
    }

    Ok(saved_count)
}

fn scope_label(scope: &SecretScope) -> String {
    match scope {
        SecretScope::Collection => String::from("Collection"),
        SecretScope::Environment(name) => name.clone(),
        SecretScope::Folder(locator) => format!("Folder {locator}"),
        SecretScope::Request(locator) => format!("Request {locator}"),
    }
}

fn form_state_id() -> egui::Id {
    egui::Id::new("team_secret_requirements_form")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cottonapi_core::{Body, KeyValue, Method, RawLanguage, Variable};

    #[test]
    fn merged_request_keeps_tab_edits_and_uses_resolved_variables() {
        let mut tab_request = Request::new(
            "Ping",
            Method::new("POST"),
            "https://api.example.test/edited",
        );
        tab_request
            .headers
            .push(KeyValue::new("X-Trace", "edited"));
        tab_request.body = Body::raw(RawLanguage::Json, "{\"edited\":true}");
        tab_request
            .variables
            .push(Variable::new("tab_only", "tab-value"));

        let mut resolved = Request::new(
            "Ping",
            Method::new("GET"),
            "https://api.example.test/original",
        );
        resolved
            .headers
            .push(KeyValue::new("X-Resolved", "ignored"));
        resolved.variables = vec![Variable::new("token", "resolved-secret")];
        resolved.post_response_variables = vec![Variable::new("session", "resolved-session")];

        let merged = merge_request_with_resolved(&tab_request, Some(&resolved));

        assert_eq!(merged.url, "https://api.example.test/edited");
        assert_eq!(merged.method, Method::new("POST"));
        assert_eq!(merged.headers, vec![KeyValue::new("X-Trace", "edited")]);
        assert_eq!(
            merged.body,
            Body::raw(RawLanguage::Json, "{\"edited\":true}")
        );
        assert_eq!(merged.variables.len(), 2);
        assert_eq!(merged.variables[0], Variable::new("tab_only", "tab-value"));
        assert_eq!(merged.variables[1], resolved.variables[0]);
        assert_eq!(
            merged.post_response_variables,
            resolved.post_response_variables
        );
    }

    #[test]
    fn merged_request_overlays_secret_over_empty_tab_variable() {
        let mut tab_request = Request::new("Ping", Method::new("GET"), "https://api.example.test");
        tab_request.variables.push(Variable {
            secret: true,
            ..Variable::new("api_key", "")
        });

        let mut resolved = Request::new("Ping", Method::new("GET"), "https://api.example.test");
        resolved.variables.push(Variable {
            secret: true,
            ..Variable::new("api_key", "resolved-key")
        });

        let merged = merge_request_with_resolved(&tab_request, Some(&resolved));

        assert_eq!(merged.variables.len(), 1);
        assert_eq!(merged.variables[0].value, "resolved-key");
    }
}
