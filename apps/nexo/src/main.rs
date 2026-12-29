// SPDX-License-Identifier: MIT OR Apache-2.0
//! Nexo's desktop app: the engineering life cycle (requirements, parts, verification, risks,
//! changes and baselines) in one project file, native egui, drawn in the Nodalia Design Language.
//!
//! `NEXO_CONFIG_DIR` keeps the preferences somewhere else than the platform's config folder,
//! which is how two copies run side by side on one computer.

// A window app on Windows: no console opens beside it.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

mod app;
mod chrome;
mod inspector;
#[cfg(target_os = "linux")]
mod linux_menu;
#[cfg(any(target_os = "linux", test))]
mod menu;
mod overlays;
mod panels;
mod ui;
mod updates;
mod views;
mod widgets;

use std::path::PathBuf;
use std::process::ExitCode;

use nexo_app::settings::Settings;

fn main() -> ExitCode {
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("nexo-app {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                println!(
                    "Usage: nexo-app [FILE.nexo]...\n\nNEXO_CONFIG_DIR=<folder> keeps the preferences in <folder>."
                );
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
    }
    // A launch that only names files goes to the Nexo already running, which opens them; macOS
    // hands Finder's files over as an Apple event instead of arguments. Copies run side by side
    // with their own `NEXO_CONFIG_DIR` are apps of their own.
    let opener = match nodalia_open::Config::new(nexo_app::APP_ID)
        .hand_over(std::env::var_os("NEXO_CONFIG_DIR").is_none())
        .start(std::env::args_os().skip(1))
    {
        nodalia_open::Launch::Forwarded => return ExitCode::SUCCESS,
        nodalia_open::Launch::Run(opener) => opener,
    };
    let open: Vec<PathBuf> = opener.initial_files().to_vec();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let settings = Settings::load();
    let ndl_controls = chrome::NDL_CONTROLS_POSSIBLE && !settings.native_window_controls;
    let mut viewport = chrome::frame(
        egui::ViewportBuilder::default()
            .with_title(nexo_app::NAME)
            .with_app_id(nexo_app::APP_ID)
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([860.0, 560.0]),
        ndl_controls,
    );
    if let Some((width, height, rgba)) = nexo_app::icon::rgba(nexo_app::icon::LARGE) {
        viewport = viewport.with_icon(egui::IconData {
            rgba,
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(height).unwrap_or(0),
        });
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        nexo_app::NAME,
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::App::new(cc, settings, open, opener)) as Box<dyn eframe::App>)
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nexo-app: {e}");
            ExitCode::FAILURE
        }
    }
}
