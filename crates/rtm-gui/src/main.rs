//! The desktop app.

// Without this, Windows opens a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icons;
mod source;
mod system_fonts;
mod window;

use eframe::{NativeOptions, egui};
use rtm_engine::Monitor;
use rtm_ui::{App, NAME, fonts, theme};
use std::{
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// The pages in a window of this system.
struct Desktop {
    app: App,
    hidden: Arc<AtomicBool>,
    title_bar: window::TitleBar,
}

impl eframe::App for Desktop {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.app
            .save(&mut |key, value| storage.set_string(key, value));
    }

    /// The size of the window is kept, but not which menu was open.
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.title_bar.update(frame, ui.visuals().dark_mode);
        let minimized = ui.input(|input| input.viewport().minimized == Some(true));
        self.hidden.store(minimized, Ordering::Relaxed);
        self.app.ui(ui);
    }
}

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
            let context = creation.egui_ctx.clone();
            let [regular, semibold] = system_fonts::read();
            fonts::install(&context, regular, semibold);
            theme::install(&context);
            let hidden = Arc::new(AtomicBool::new(false));
            let is_hidden = Arc::clone(&hidden);
            let repaint = context.clone();
            let monitor = Monitor::start(move || {
                // Keep the history while the window is minimized, but draw nothing.
                if !is_hidden.load(Ordering::Relaxed) {
                    repaint.request_repaint();
                }
            })?;
            let saved = |key: &str| creation.storage.and_then(|storage| storage.get_string(key));
            let app = App::new(
                &context,
                Box::new(source::Local(monitor)),
                Box::new(icons::Icons::new(&context)),
                &saved,
            );
            Ok(Box::new(Desktop {
                app,
                hidden,
                title_bar: window::TitleBar::default(),
            }))
        }),
    )
}
