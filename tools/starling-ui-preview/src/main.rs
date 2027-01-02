use eframe::egui;
use starling_ui_preview::PreviewApp;

fn main() -> eframe::Result {
    eframe::run_native(
        "Starling PvP UI Preview",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1280.0, 720.0])
                .with_min_inner_size([800.0, 450.0]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(PreviewApp::new(cc)))),
    )
}
