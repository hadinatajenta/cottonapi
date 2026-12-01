use std::path::Path;

use cottonapi_core::Collection;
use cottonapi_team::convert::{convert_collection, ConvertOptions, GitInit};
use cottonapi_team::layout::read_collection;
use cottonapi_team::secrets::{
    clear_secret_values, collect_secret_entries, store_secret_entries, LayeredStore,
};

use crate::state::CollectionEntry;

pub fn pick_and_convert(entry: &mut CollectionEntry) -> Option<Result<String, String>> {
    let target = rfd::FileDialog::new().pick_folder()?;
    Some(convert_entry(entry, &target))
}

fn convert_entry(entry: &mut CollectionEntry, target: &Path) -> Result<String, String> {
    let outcome = convert_collection(&mut entry.collection, target, &ConvertOptions::default())
        .map_err(|error| format!("convert failed: {error}"))?;

    entry.source_path = Some(target.to_path_buf());
    entry.source_kind = String::from("team");

    let git_status = match outcome.git {
        GitInit::Initialized => String::from("git repository initialized"),
        GitInit::Skipped => String::from("git initialization skipped"),
        GitInit::Failed(message) => format!("git setup failed: {message}"),
    };

    let mut message = format!(
        "Converted `{}` to a team collection at {} ({git_status})",
        entry.collection.name,
        target.display()
    );

    if !collect_secret_entries(&entry.collection).is_empty() {
        let store = LayeredStore::open(target);
        match store_secret_entries(&entry.collection, &store, &collection_id(entry)) {
            Ok(saved_count) => {
                clear_secret_values(&mut entry.collection);
                message.push_str(&format!("; {saved_count} secret values saved"));
            }
            Err(error) => {
                message.push_str(&format!("; secret store failed: {error}"));
            }
        }
    }

    Ok(message)
}

fn collection_id(entry: &CollectionEntry) -> String {
    match entry.collection.root.id.as_deref() {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => entry.id.clone(),
    }
}

pub fn refresh_team_collection(path: &Path) -> Result<Collection, String> {
    read_collection(path).map_err(|error| error.to_string())
}
