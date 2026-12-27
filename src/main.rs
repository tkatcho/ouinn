//! Porchlight: a desktop community chat interface in pure Rust.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod apps;
mod art;
mod audio;
mod capture;
mod clean;
mod data;
mod door;
mod emoji_table;
#[allow(dead_code)]
#[cfg(windows)]
mod gpu;
mod icons;
mod keep;
mod juke;
mod kit;
mod live;
#[cfg(test)]
mod checks;
mod media;
mod pages;
mod plans;
mod shots;
mod theme;
mod update;
mod video;
mod views;
mod world;

use eframe::egui;

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--quit") { door::ask("quit"); return Ok(()) }
    if std::env::args().any(|a| a == "--after-update") {
        // The old one is still on its way out.
        for _ in 0..100 { if !porchlight_core::busy(&live::home()) { break } std::thread::sleep(std::time::Duration::from_millis(100)) }
    }
    update::tidy();
    // One copy at a time. A second start brings up the first.
    if std::env::var_os("PORCHLIGHT_SHOTS").is_none() && porchlight_core::busy(&live::home()) && door::ask("show") { return Ok(()) }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Porchlight").with_app_id("porchlight").with_inner_size([1360.0, 860.0]).with_min_inner_size([920.0, 600.0]).with_icon(art::app_icon()),
        ..Default::default()
    };
    eframe::run_native("Porchlight", opts, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
