#![windows_subsystem = "windows"]

use sweep::ui::SweepApp;

fn main() {
    if !sweep::instance::claim() {
        return;
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Sweep")
        .with_app_id("sweep")
        .with_inner_size([1120.0, 720.0])
        .with_min_inner_size([820.0, 500.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Sweep",
        options,
        Box::new(|cc| {
            sweep::instance::set_context(&cc.egui_ctx);
            Ok(Box::new(SweepApp::new(&cc.egui_ctx)))
        }),
    );
    if let Err(e) = result {
        rfd::MessageDialog::new()
            .set_title("Sweep")
            .set_description(format!("Sweep could not open its window: {e}"))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}
