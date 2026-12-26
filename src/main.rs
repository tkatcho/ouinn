//! Porchlight: a desktop community chat interface in pure Rust.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod art;
mod audio;
mod capture;
mod clean;
mod data;
mod emoji_table;
#[allow(dead_code)]
mod icons;
mod kit;
mod media;
mod shots;
mod theme;
mod views;

use eframe::egui;

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Porchlight").with_app_id("porchlight").with_inner_size([1360.0, 860.0]).with_min_inner_size([920.0, 600.0]).with_icon(art::app_icon()),
        ..Default::default()
    };
    eframe::run_native("Porchlight", opts, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
