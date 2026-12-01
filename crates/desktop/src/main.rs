#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autocomplete;
mod collection_merge;
mod contract_map;
mod highlight;
mod runner;
mod state;
mod storage;
mod theme;
mod ui_kit;
mod views;

use std::path::PathBuf;

use eframe::egui;

#[derive(Default)]
pub struct LaunchConfig {
    pub open_path: Option<PathBuf>,
    pub smoke: bool,
    pub screenshot_path: Option<PathBuf>,
    pub initial_tab: Option<String>,
    pub initial_split: Option<String>,
    pub initial_theme: Option<String>,
    pub demo_error: bool,
}

const WINDOW_ICON_PNG: &[u8] = include_bytes!("../../../assets/AppIcon-256.png");

#[cfg(target_os = "macos")]
fn is_macos_app_bundle_exe(exe: &std::path::Path) -> bool {
    let Some(macos_dir) = exe.parent() else {
        return false;
    };
    let Some(contents_dir) = macos_dir.parent() else {
        return false;
    };
    let Some(bundle_dir) = contents_dir.parent() else {
        return false;
    };
    macos_dir.file_name().is_some_and(|name| name == "MacOS")
        && contents_dir
            .file_name()
            .is_some_and(|name| name == "Contents")
        && bundle_dir.extension().is_some_and(|ext| ext == "app")
        && contents_dir.join("Resources").join("AppIcon.icns").is_file()
}

fn load_window_icon() -> Option<egui::IconData> {
    #[cfg(target_os = "macos")]
    if std::env::current_exe()
        .ok()
        .is_some_and(|exe| is_macos_app_bundle_exe(&exe))
    {
        return Some(egui::IconData::default());
    }

    eframe::icon_data::from_png_bytes(WINDOW_ICON_PNG).ok()
}

fn parse_cli_args() -> LaunchConfig {
    let mut args = std::env::args().skip(1);
    let mut cfg = LaunchConfig::default();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke" => cfg.smoke = true,
            "--open" => {
                if let Some(val) = args.next() {
                    cfg.open_path = Some(PathBuf::from(val));
                }
            }
            "--screenshot" => {
                if let Some(val) = args.next() {
                    cfg.screenshot_path = Some(PathBuf::from(val));
                }
            }
            "--tab" => {
                cfg.initial_tab = args.next();
            }
            "--split" => {
                cfg.initial_split = args.next();
            }
            "--theme" => {
                cfg.initial_theme = args.next();
            }
            "--demo-error" => cfg.demo_error = true,
            other if !other.starts_with('-') && cfg.open_path.is_none() => {
                cfg.open_path = Some(PathBuf::from(other));
            }
            _ => {}
        }
    }

    cfg
}

fn main() -> eframe::Result<()> {
    let cfg = parse_cli_args();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("CottonAPI")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([960.0, 620.0]);

    if cfg!(target_os = "macos") {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "CottonAPI",
        options,
        Box::new(move |cc| Ok(Box::new(app::CottonApiApp::new(cc, cfg)))),
    )
}
