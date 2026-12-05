//! NovaHub for Linux — native Rust port of the GameSir Nova Lite tester.
//!
//! The original is a WPF application (MIT, Otavio Sousa). This port keeps the
//! same behaviour and artwork while replacing XInput/HID with evdev/gilrs and
//! sysfs. It only reads from the controller; no configuration is written.

mod app;
mod controller;
mod i18n;
mod settings;
mod svg;
mod theme;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 880.0])
            .with_min_inner_size([980.0, 700.0])
            .with_decorations(false)
            .with_title("Nova Linux"),
        ..Default::default()
    };
    eframe::run_native(
        "Nova Linux",
        options,
        Box::new(|cc| Ok(Box::new(app::NovaHubApp::new(cc)))),
    )
}
