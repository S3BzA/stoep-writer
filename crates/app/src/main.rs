// Release builds on Windows should not open a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::ViewportBuilder;
use eframe::icon_data::from_png_bytes;
use stoep_writer::app::{App, Places};
use stoep_writer::frame;

fn main() -> eframe::Result {
    let icon = from_png_bytes(include_bytes!("../../../assets/icon.png"));
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Stoep Writer")
            .with_app_id("stoep-writer")
            .with_icon(icon.expect("the bundled icon is a picture"))
            .with_decorations(!frame::OWN)
            .with_inner_size([1240.0, 860.0])
            .with_min_inner_size([720.0, 480.0]),
        centered: true,
        window_builder: Some(Box::new(frame::fit)),
        ..Default::default()
    };
    eframe::run_native(
        "Stoep Writer",
        options,
        Box::new(|cc| Ok(Box::new(App::open(Places::find(), cc)))),
    )
}
