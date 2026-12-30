#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod annotations;
mod app;
mod audio;
mod dialogs;
mod documents;
mod icons;
mod ipc;
mod pdf_engine;
mod presentation;
mod print_win;
mod state;
mod student;
mod theme;
mod translator;
mod updater;
mod v4_tools;
mod win_services;

use std::path::PathBuf;

fn load_app_icon() -> egui::IconData {
    const RGBA: &[u8] = include_bytes!("../assets/icon_64.rgba");
    egui::IconData {
        rgba: RGBA.to_vec(),
        width: 64,
        height: 64,
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let force_new_instance = args.iter().any(|a| a == "--new-instance");
    let initial_files: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter(|a| a != "--new-instance")
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();

    // Single-instance behavior: forward newly opened files to an already-running Rust PDF window!
    if !force_new_instance && ipc::try_forward_to_running_instance(&initial_files) {
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rust PDF")
            .with_inner_size([1340.0, 880.0])
            .with_min_inner_size([720.0, 480.0])
            .with_drag_and_drop(true)
            .with_icon(load_app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "Rust PDF",
        options,
        Box::new(move |cc| Ok(Box::new(app::RustPdfApp::new(cc, initial_files)))),
    )
}
