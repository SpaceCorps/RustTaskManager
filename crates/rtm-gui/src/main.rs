//! The desktop app.

// Without this, Windows opens a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod chart;
mod fonts;
mod glyph;
mod history;
mod icons;
mod list;
mod performance;
mod ports;
mod settings;
mod start;
mod theme;
mod widgets;
mod window;

use eframe::{NativeOptions, egui};
use rtm_engine::Monitor;
use std::{
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const NAME: &str = "RustTaskManager";

fn main() -> ExitCode {
    let result = open(NativeOptions::default());
    // Some virtual machines and remote desktops have no Direct3D that works.
    #[cfg(windows)]
    let result = result.or_else(|error| {
        eprintln!("{NAME}: {error}. Trying OpenGL.");
        open(NativeOptions {
            renderer: eframe::Renderer::Glow,
            ..NativeOptions::default()
        })
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{NAME}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn open(mut options: NativeOptions) -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(NAME)
        .with_app_id("rust-task-manager")
        .with_inner_size([1120.0, 740.0])
        .with_min_inner_size([760.0, 480.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    options.viewport = viewport;
    // Plain rectangles and text need no multisampling or depth buffer.
    options.multisampling = 0;
    #[cfg(any(windows, target_os = "macos"))]
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        // Do not wake up the fast GPU of a laptop for a few charts.
        setup.power_preference = eframe::wgpu::PowerPreference::LowPower;
    }
    eframe::run_native(
        NAME,
        options,
        Box::new(|creation| {
            fonts::install(&creation.egui_ctx);
            theme::install(&creation.egui_ctx);
            let context = creation.egui_ctx.clone();
            let hidden = Arc::new(AtomicBool::new(false));
            let is_hidden = Arc::clone(&hidden);
            let monitor = Monitor::start(move || {
                // Keep the history while the window is minimized, but draw nothing.
                if !is_hidden.load(Ordering::Relaxed) {
                    context.request_repaint();
                }
            })?;
            Ok(Box::new(app::App::new(creation, monitor, hidden)))
        }),
    )
}
