mod app;
mod daemon;
mod device;
mod graph_editor;
mod steps_editor;
mod theme;
mod views;
mod widgets;

use app::App;
use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 720.0])
            .with_app_id("macro-hub")
            .with_title("Macro Hub"),
        ..Default::default()
    };
    eframe::run_native(
        "Macro Hub",
        options,
        Box::new(|cc| {
            let app = App::new();
            theme::install_fonts(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx, app.ui_cfg.color(), app.ui_cfg.scale);
            Ok(Box::new(app))
        }),
    )
}
