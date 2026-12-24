//! The desktop interface.
mod actions;
mod app;
mod audio;
mod browser;
mod controls;
mod doc;
mod editor;
mod export;
mod generate;
mod midi;
mod mixer;
mod modulation;
mod perform;
mod prefs;
mod roll;
mod scope;
mod settings;
mod song;
mod sound;
mod steps;
mod theme;
mod tracker;
mod tracks;
mod transport;
mod widgets;

pub use app::App;

pub const NAME: &str = "Pulsefern";

/// Open the main window and run until it is closed.
pub fn run(open: Option<std::path::PathBuf>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(NAME)
            .with_app_id("pulsefern")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([980.0, 620.0]),
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native(NAME, options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx, open)))))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod m6_tests;
#[cfg(test)]
mod m7_tests;
#[cfg(test)]
mod ui_tests;
