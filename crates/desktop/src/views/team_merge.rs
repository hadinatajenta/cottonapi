use std::path::Path;

use cottonapi_team::git::complete_conflict_resolution;
use cottonapi_team::git::runner::GitRunner;
use cottonapi_team::layout::write_collection_over;
use cottonapi_team::merge::{
    clear_merge_state, load_merge_state, merge_state_path, resolve_conflicts, ConflictKind,
    ConflictResolution, MergeItemKind, ThreeWayMerge,
};
use eframe::egui;

use crate::state::{CollectionEntry, ToastTone, WorkspaceState};
use crate::theme::Palette;
use crate::ui_kit::{caption, icon, primary_button, secondary_button};

const PREVIEW_LIMIT: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MergeChoice {
    Ours,
    Theirs,
    Both,
    Custom,
}

#[derive(Clone)]
struct ResolveFormState {
    open: bool,
    merge: ThreeWayMerge,
    collection_idx: usize,
    choices: Vec<MergeChoice>,
    custom: Vec<String>,
    error: Option<String>,
}

pub fn has_saved_merge(entry: &CollectionEntry) -> bool {
    repository(entry).is_some_and(|repository| merge_state_path(repository).is_file())
}

pub fn open_resolver(ctx: &egui::Context, state: &mut WorkspaceState, collection_idx: usize) {
    let Some(entry) = state.collections.get(collection_idx) else {
        state.set_toast(ToastTone::Error, "Collection not found");
        return;
    };
    let Some(repository) = repository(entry).map(Path::to_path_buf) else {
        state.set_toast(
            ToastTone::Error,
            "Resolve conflicts is only available for team collections with a source folder",
        );
        return;
    };

    match load_merge_state(&merge_state_path(&repository)) {
        Ok(Some(merge)) => {
            let conflict_count = merge.conflicts.len();
            let form = ResolveFormState {
                open: true,
                merge,
                collection_idx,
                choices: vec![MergeChoice::Ours; conflict_count],
                custom: vec![String::new(); conflict_count],
                error: None,
            };
            ctx.data_mut(|data| data.insert_temp(form_id(), form));
        }
        Ok(None) => state.set_toast(ToastTone::Info, "No pending merge"),
        Err(error) => state.set_toast(
            ToastTone::Error,
            format!("Could not load merge state: {error}"),
        ),
    }
}

pub fn render(ctx: &egui::Context, palette: Palette, state: &mut WorkspaceState) {
    let Some(mut form) = ctx.data_mut(|data| data.get_temp::<ResolveFormState>(form_id())) else {
        return;
    };
    if !form.open {
        return;
    }

    let conflict_count = form.merge.conflicts.len();
    form.choices.resize(conflict_count, MergeChoice::Ours);
    form.custom.resize(conflict_count, String::new());

    let mut is_cancelled = false;
    let mut is_apply_requested = false;

    egui::Window::new("Resolve conflicts")
        .id(egui::Id::new("team_merge_resolve_window"))
        .resizable(false)
        .collapsible(false)
        .default_width(560.0)
        .show(ctx, |ui| {
            caption(
                ui,
                palette,
                "Choose how each conflict is resolved before writing the collection back.",
            );
            ui.add_space(8.0);

            egui::ScrollArea::vertical()
                .max_height(460.0)
                .show(ui, |ui| {
                    for index in 0..conflict_count {
                        render_conflict(ui, palette, &mut form, index);
                    }
                });

            if let Some(error) = &form.error {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(error).size(12.0).color(palette.danger));
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if primary_button(ui, palette, icon::CHECK, "Apply", true).clicked() {
                    is_apply_requested = true;
                }
                if secondary_button(ui, palette, icon::X, "Cancel", true).clicked() {
                    is_cancelled = true;
                }
            });
        });

    if is_cancelled {
        form.open = false;
    }

    if is_apply_requested {
        submit(&mut form, state);
    }

    ctx.data_mut(|data| data.insert_temp(form_id(), form));
}

fn render_conflict(ui: &mut egui::Ui, palette: Palette, form: &mut ResolveFormState, index: usize) {
    let conflict = form.merge.conflicts[index].clone();

    if index > 0 {
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);
    }

    ui.label(
        egui::RichText::new(format!(
            "{} {}",
            item_kind_label(conflict.item.kind),
            conflict.item.name
        ))
        .size(13.0)
        .strong()
        .color(palette.text_primary),
    );
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(format!("Field: {}", conflict.field))
            .size(11.5)
            .color(palette.text_muted),
    );
    ui.label(
        egui::RichText::new(format!("Kind: {}", conflict_kind_label(conflict.kind)))
            .size(11.5)
            .color(palette.text_muted),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(format!("Ours: {}", preview(conflict.ours.as_deref())))
            .size(11.5)
            .color(palette.success),
    );
    ui.label(
        egui::RichText::new(format!("Theirs: {}", preview(conflict.theirs.as_deref())))
            .size(11.5)
            .color(palette.info),
    );
    ui.add_space(4.0);

    let previous_choice = form.choices[index];
    ui.horizontal(|ui| {
        ui.radio_value(&mut form.choices[index], MergeChoice::Ours, "Ours");
        ui.radio_value(&mut form.choices[index], MergeChoice::Theirs, "Theirs");
        ui.radio_value(&mut form.choices[index], MergeChoice::Both, "Both");
        ui.radio_value(&mut form.choices[index], MergeChoice::Custom, "Custom");
    });

    if previous_choice != MergeChoice::Custom && form.choices[index] == MergeChoice::Custom {
        form.custom[index] = custom_value(conflict.ours.as_deref());
    }

    if form.choices[index] == MergeChoice::Custom {
        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::multiline(&mut form.custom[index])
                .id_salt(("team_merge_custom", index))
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
    }
}

fn submit(form: &mut ResolveFormState, state: &mut WorkspaceState) {
    match apply_resolution(form, state) {
        Ok(()) => {
            form.open = false;
            form.error = None;
            state.set_toast(ToastTone::Success, "Conflicts resolved");
        }
        Err(message) => form.error = Some(message),
    }
}

fn apply_resolution(form: &ResolveFormState, state: &mut WorkspaceState) -> Result<(), String> {
    let repository = state
        .collections
        .get(form.collection_idx)
        .and_then(repository)
        .map(Path::to_path_buf)
        .ok_or_else(|| String::from("Collection not found"))?;

    let resolutions: Vec<ConflictResolution> = form
        .choices
        .iter()
        .enumerate()
        .map(|(index, choice)| match choice {
            MergeChoice::Ours => ConflictResolution::Ours,
            MergeChoice::Theirs => ConflictResolution::Theirs,
            MergeChoice::Both => ConflictResolution::Both,
            MergeChoice::Custom => {
                ConflictResolution::Custom(form.custom.get(index).cloned().unwrap_or_default())
            }
        })
        .collect();

    let mut resolved =
        resolve_conflicts(&form.merge, &resolutions).map_err(|error| error.to_string())?;
    write_collection_over(&mut resolved, &repository).map_err(|error| error.to_string())?;
    complete_conflict_resolution(&GitRunner::new(&repository))
        .map_err(|error| error.message)?;

    let Some(entry) = state.collections.get_mut(form.collection_idx) else {
        return Err(String::from("Collection not found"));
    };
    entry.collection = resolved;

    clear_merge_state(&merge_state_path(&repository)).map_err(|error| error.to_string())?;
    crate::views::team_perms::invalidate_cache(&repository);
    crate::views::team_git::refresh_status(&repository);
    Ok(())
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

fn item_kind_label(kind: MergeItemKind) -> &'static str {
    match kind {
        MergeItemKind::Collection => "Collection",
        MergeItemKind::Folder => "Folder",
        MergeItemKind::Request => "Request",
        MergeItemKind::Environment => "Environment",
    }
}

fn conflict_kind_label(kind: ConflictKind) -> &'static str {
    match kind {
        ConflictKind::FieldValue => "field value",
        ConflictKind::ModifyDelete => "modify/delete",
        ConflictKind::AddAdd => "add/add",
    }
}

fn preview(value: Option<&str>) -> String {
    let Some(value) = value else {
        return String::from("(deleted)");
    };

    let mut preview: String = value.chars().take(PREVIEW_LIMIT).collect();
    if value.chars().count() > PREVIEW_LIMIT {
        preview.push('…');
    }
    preview
}

fn custom_value(value: Option<&str>) -> String {
    let Some(value) = value else {
        return String::new();
    };

    match serde_json::from_str::<serde_json::Value>(value) {
        Ok(parsed) => serde_json::to_string_pretty(&parsed).unwrap_or_else(|_| value.to_string()),
        Err(_) => value.to_string(),
    }
}

fn form_id() -> egui::Id {
    egui::Id::new("team_merge_resolve_form")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cottonapi_core::{Collection, Item, Method, Request};
    use cottonapi_team::layout::{read_collection, write_collection};
    use cottonapi_team::merge::{merge_collections, save_merge_state};

    #[test]
    fn preview_marks_missing_side_as_deleted() {
        assert_eq!(preview(None), "(deleted)");
    }

    #[test]
    fn preview_truncates_long_values() {
        let value = "a".repeat(PREVIEW_LIMIT + 20);
        let rendered = preview(Some(&value));

        assert_eq!(rendered.chars().count(), PREVIEW_LIMIT + 1);
        assert!(rendered.ends_with('…'));
    }

    #[test]
    fn custom_value_formats_json() {
        assert_eq!(custom_value(Some("\"/ours\"")), "\"/ours\"");
        assert_eq!(custom_value(None), "");
    }

    #[test]
    fn has_saved_merge_requires_team_collection() {
        let directory = std::env::temp_dir().join(format!(
            "cottonapi-team-merge-ui-{}",
            cottonapi_team::new_id()
        ));
        let entry = CollectionEntry {
            id: String::from("col-1"),
            collection: Collection::new("Team"),
            source_path: Some(directory.clone()),
            source_kind: String::from("team"),
        };
        let workspace_entry = CollectionEntry {
            source_path: Some(directory.clone()),
            source_kind: String::from("workspace"),
            ..entry.clone()
        };

        std::fs::create_dir_all(directory.join(".cottonapi")).expect("create state directory");
        std::fs::write(directory.join(".cottonapi/merge-state.json"), "{}").expect("write state");

        assert!(has_saved_merge(&entry));
        assert!(!has_saved_merge(&workspace_entry));

        std::fs::remove_dir_all(directory).expect("remove state directory");
    }

    #[test]
    fn apply_resolution_writes_back_and_clears_state() {
        let directory = std::env::temp_dir().join(format!(
            "cottonapi-team-merge-apply-{}",
            cottonapi_team::new_id()
        ));
        let mut ours = Collection::new("Team");
        let mut request = Request::new("Ping", Method::new("GET"), "https://api.example.test/ours");
        request.id = Some(String::from("req-1"));
        ours.root.items.push(Item::Request(Box::new(request)));
        write_collection(&mut ours, &directory).expect("write collection");

        let mut base = ours.clone();
        let Item::Request(base_request) = &mut base.root.items[0] else {
            panic!("expected request");
        };
        base_request.url = String::from("https://api.example.test/base");

        let mut theirs = ours.clone();
        let Item::Request(their_request) = &mut theirs.root.items[0] else {
            panic!("expected request");
        };
        their_request.url = String::from("https://api.example.test/theirs");

        let merge = merge_collections(&base, &ours, &theirs);
        save_merge_state(&merge_state_path(&directory), &merge).expect("save merge state");

        let mut state = WorkspaceState::new();
        state.collections.push(CollectionEntry {
            id: String::from("col-1"),
            collection: ours,
            source_path: Some(directory.clone()),
            source_kind: String::from("team"),
        });
        let form = ResolveFormState {
            open: true,
            merge,
            collection_idx: 0,
            choices: vec![MergeChoice::Theirs],
            custom: vec![String::new()],
            error: None,
        };

        apply_resolution(&form, &mut state).expect("apply resolution");

        assert!(!merge_state_path(&directory).exists());
        let stored = read_collection(&directory).expect("read collection");
        assert_eq!(stored, state.collections[0].collection);
        let Item::Request(stored_request) = &stored.root.items[0] else {
            panic!("expected request");
        };
        assert_eq!(stored_request.url, "https://api.example.test/theirs");

        std::fs::remove_dir_all(directory).expect("remove collection directory");
    }
}
