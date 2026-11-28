mod app;
mod components;
mod config;
mod i18n;
mod icon_cache;
mod theme;

use std::sync::Arc;

const LOGO_PNG_BYTES: &[u8] = include_bytes!("../../../assets/logo.png");

fn load_app_icon() -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(LOGO_PNG_BYTES).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("OxideScan")
        .with_app_id("oxidescan")
        .with_decorations(false)
        .with_transparent(true)
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([900.0, 580.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "OxideScan",
        native_options,
        Box::new(|cc| Ok(Box::new(app::OxideScanApp::new(cc, LOGO_PNG_BYTES)))),
    )
}
