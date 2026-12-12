mod app;
mod components;
mod config;
mod i18n;
mod icon_cache;
mod theme;

use std::sync::Arc;

use config::{AppConfig, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};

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

    let cfg = AppConfig::load();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("OxideScan")
        .with_app_id("oxidescan")
        .with_decorations(false)
        .with_transparent(true)
        .with_inner_size([cfg.window_width, cfg.window_height])
        .with_min_inner_size([MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT]);

    if let (Some(x), Some(y)) = (cfg.window_x, cfg.window_y) {
        viewport = viewport.with_position([x, y]);
    }
    if cfg.window_maximized {
        viewport = viewport.with_maximized(true);
    }

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    // Su Linux X11/Wayland il compositor di sistema applica già il VSync; disabilitare il doppio
    // VSync bloccante in GLX evita lo stallo di 16.6ms durante il ridimensionamento della finestra
    // (causa primaria di stretching e artefatti visivi su X11 Mutter + Mesa GLX).
    let enable_vsync = std::env::var("OXIDESCAN_VSYNC")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(!cfg!(target_os = "linux"));

    let native_options = eframe::NativeOptions {
        viewport,
        vsync: enable_vsync,
        persist_window: false,
        ..Default::default()
    };

    eframe::run_native(
        "OxideScan",
        native_options,
        Box::new(move |cc| Ok(Box::new(app::OxideScanApp::new(cc, LOGO_PNG_BYTES, cfg)))),
    )
}
