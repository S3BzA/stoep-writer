// Release builds on Windows should not open a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{IconData, ViewportBuilder};
use stoep_writer::app::{App, Places};
use stoep_writer::frame;

/// A folded page on a warm ground, drawn here so there is no image to ship.
fn icon() -> IconData {
    const N: usize = 64;
    let mut rgba = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let page = (14..50).contains(&x) && (8..56).contains(&y);
            let fold = x + 8 > y + 46 && x >= 38 && y < 20;
            let line = page && !fold && (20..44).contains(&x) && y >= 24 && y % 8 < 2 && y < 50;
            let last = line && y >= 48;
            rgba.extend(match (page, fold, line) {
                (true, false, true) if !last => [0x96, 0x54, 0x2E, 255],
                (true, false, _) => [0xFB, 0xF4, 0xE2, 255],
                _ => [0x96, 0x54, 0x2E, 255],
            });
        }
    }
    IconData { rgba, width: N as u32, height: N as u32 }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Stoep Writer")
            .with_app_id("stoep-writer")
            .with_icon(icon())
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
