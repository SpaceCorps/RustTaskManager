//! The desktop app in a canvas. The page around it fetches the readings: it
//! asks [`TaskManager::wanted`] what to fetch and when, and hands the text of
//! `rtm reading` to [`TaskManager::reading`].
//!
//! Only builds for the web. Everywhere else this crate is empty.

#![cfg(target_arch = "wasm32")]

use eframe::egui;
use rtm_feed::Feed;
use rtm_ui::{App, NoIcons, fonts, theme};
use std::{cell::RefCell, rc::Rc, time::Duration};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

/// The desktop app loads these from the system on Linux. A browser lets nobody
/// read its fonts, so they come along.
const REGULAR: &[u8] = include_bytes!("../fonts/NotoSans-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../fonts/NotoSans-Bold.ttf");

struct Web {
    app: App,
}

impl eframe::App for Web {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.app
            .save(&mut |key, value| storage.set_string(key, value));
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.app.ui(ui);
    }
}

#[wasm_bindgen]
pub struct TaskManager {
    feed: Feed,
    context: Rc<RefCell<Option<egui::Context>>>,
    runner: eframe::WebRunner,
}

/// Time since the page was opened.
fn clock() -> Duration {
    let now = web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |performance| performance.now());
    Duration::from_secs_f64(now.max(0.0) / 1000.0)
}

#[wasm_bindgen]
impl TaskManager {
    /// Draws into `canvas`. `interval_ms` is how often to read until the person
    /// picks another speed.
    pub async fn start(
        canvas: HtmlCanvasElement,
        interval_ms: u32,
    ) -> Result<TaskManager, JsValue> {
        let feed = Feed::new(clock);
        let context = Rc::new(RefCell::new(None));
        let runner = eframe::WebRunner::new();
        let (for_app, keep) = (feed.clone(), Rc::clone(&context));
        runner
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |creation| {
                    let context = creation.egui_ctx.clone();
                    fonts::install(&context, Some(REGULAR.to_vec()), Some(BOLD.to_vec()));
                    theme::install(&context);
                    for_app.start_at(Duration::from_millis(interval_ms.into()));
                    let saved =
                        |key: &str| creation.storage.and_then(|storage| storage.get_string(key));
                    let app = App::new(&context, Box::new(for_app), Box::new(NoIcons), &saved);
                    *keep.borrow_mut() = Some(context);
                    Ok(Box::new(Web { app }))
                }),
            )
            .await?;
        Ok(Self {
            feed,
            context,
            runner,
        })
    }

    fn repaint(&self) {
        if let Some(context) = &*self.context.borrow() {
            context.request_repaint();
        }
    }

    /// Takes over the text of `rtm reading`.
    pub fn reading(&self, text: &str) {
        self.feed.reading(text);
        self.repaint();
    }

    /// Says why there is no new reading.
    pub fn failed(&self, why: String) {
        self.feed.failed(why);
        self.repaint();
    }

    /// What to read next, as JSON: `interval` in milliseconds, `paused`,
    /// `ports`, and `now` when the person asked for a reading at once.
    pub fn wanted(&self) -> String {
        let wanted = self.feed.wanted();
        serde_json::json!({
            "interval": wanted.interval.as_millis() as u64,
            "paused": wanted.paused,
            "ports": wanted.sockets,
            "now": wanted.now,
        })
        .to_string()
    }

    /// Why the app stopped, if it did.
    pub fn panic(&self) -> Option<String> {
        self.runner.panic_summary().map(|summary| summary.message())
    }
}
