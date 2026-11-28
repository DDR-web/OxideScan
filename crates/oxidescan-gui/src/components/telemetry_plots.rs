use std::collections::VecDeque;

use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, RichText, Rounding, Sense, Stroke, Ui, Vec2,
};
use egui_plot::{Line, Plot, PlotPoints};
use oxidescan_core::ValueType;

use crate::i18n::Language;
use crate::theme;

#[derive(Debug, Clone)]
pub struct TelemetryChannel {
    pub enabled: bool,
    pub bound_address: Option<usize>,
    pub bound_value_type: Option<ValueType>,
    pub samples: VecDeque<[f64; 2]>,
    pub max_samples: usize,
}

impl Default for TelemetryChannel {
    fn default() -> Self {
        Self {
            enabled: false,
            bound_address: None,
            bound_value_type: None,
            samples: VecDeque::with_capacity(120),
            max_samples: 120,
        }
    }
}

impl TelemetryChannel {
    pub fn clear(&mut self) {
        self.samples.clear();
        self.bound_address = None;
        self.bound_value_type = None;
        self.enabled = false;
    }

    pub fn push_sample(&mut self, t: f64, y: f64) {
        if !self.enabled {
            return;
        }
        if self.samples.len() >= self.max_samples {
            self.samples.pop_front();
        }
        self.samples.push_back([t, y]);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotExpandMode {
    Balanced,
    TopExpanded,
    BottomExpanded,
}

pub fn show_telemetry_plots(
    ui: &mut Ui,
    lang: Language,
    bandwidth_channel: &mut TelemetryChannel,
    value_channel: &mut TelemetryChannel,
    split_ratio: &mut f32,
    expand_mode: &mut PlotExpandMode,
    available_height: f32,
) {
    // Elimina lo spacing verticale implicito tra i 2 grafici e il divisore così l'altezza totale
    // corrisponde esattamente ad `available_height` al pixel (zero overflow verso il footer!)
    ui.spacing_mut().item_spacing.y = 0.0;

    let splitter_h = 8.0;
    let usable_h = (available_height - splitter_h).max(120.0);

    let effective_ratio = match *expand_mode {
        PlotExpandMode::Balanced => *split_ratio,
        PlotExpandMode::TopExpanded => 0.76,
        PlotExpandMode::BottomExpanded => 0.24,
    };

    let top_h = (usable_h * effective_ratio).clamp(48.0, (usable_h - 48.0).max(48.0));
    let bottom_h = (usable_h - top_h).max(48.0);

    let bw_title = lang
        .plot_bandwidth_title(bandwidth_channel.enabled)
        .to_string();
    if show_single_plot_card(
        ui,
        "oxide_plot_bandwidth",
        &bw_title,
        lang.plot_off_hint(),
        lang.expand_tooltip(),
        bandwidth_channel,
        *expand_mode == PlotExpandMode::TopExpanded,
        top_h,
    ) {
        *expand_mode = if *expand_mode == PlotExpandMode::TopExpanded {
            PlotExpandMode::Balanced
        } else {
            PlotExpandMode::TopExpanded
        };
    }

    // Divisore orizzontale trascinabile tra i due grafici
    let split_resp = theme::horizontal_splitter(ui, ui.available_width());
    if split_resp.dragged() {
        *expand_mode = PlotExpandMode::Balanced;
        let delta = split_resp.drag_delta().y / usable_h;
        *split_ratio = (*split_ratio + delta).clamp(0.22, 0.78);
    }

    let val_title = if let Some(addr) = value_channel.bound_address {
        format!("{} (0x{:X})", lang.plot_value_title(), addr)
    } else {
        lang.plot_value_title().to_string()
    };
    if show_single_plot_card(
        ui,
        "oxide_plot_value",
        &val_title,
        lang.plot_value_off_hint(),
        lang.expand_tooltip(),
        value_channel,
        *expand_mode == PlotExpandMode::BottomExpanded,
        bottom_h,
    ) {
        *expand_mode = if *expand_mode == PlotExpandMode::BottomExpanded {
            PlotExpandMode::Balanced
        } else {
            PlotExpandMode::BottomExpanded
        };
    }
}

#[allow(clippy::too_many_arguments)]
fn show_single_plot_card(
    ui: &mut Ui,
    plot_id: &str,
    title: &str,
    off_hint: &str,
    expand_tooltip: &str,
    channel: &mut TelemetryChannel,
    is_expanded: bool,
    card_height: f32,
) -> bool {
    let mut toggle_expand = false;

    egui::Frame::none()
        .fill(theme::BG_PANEL)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
        .show(ui, |ui| {
            let inner_h = (card_height - 12.0).max(30.0);
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);
            ui.set_width((ui.available_width() - 2.0).max(100.0));

            let header_w = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(header_w, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let text_col = if channel.enabled {
                        theme::TEXT_PRIMARY
                    } else {
                        theme::TEXT_MUTED
                    };
                    ui.label(
                        RichText::new(title)
                            .font(FontId::new(13.0, FontFamily::Proportional))
                            .color(text_col),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(2.0);
                        theme::pill_toggle(ui, &mut channel.enabled, theme::ACCENT_EMERALD);
                        ui.add_space(4.0);
                        if theme::section_expand_button(ui, is_expanded, expand_tooltip).clicked() {
                            toggle_expand = true;
                        }
                    });
                },
            );

            if inner_h < 48.0 {
                return;
            }

            ui.add_space(4.0);
            let plot_height = (inner_h - 28.0).max(24.0);

            if channel.enabled && !channel.samples.is_empty() {
                let pts: PlotPoints = channel.samples.iter().copied().collect();
                let line = Line::new(pts)
                    .color(theme::ACCENT_AMBER)
                    .width(2.0_f32)
                    .fill(0.0_f32);

                Plot::new(plot_id)
                    .height(plot_height)
                    .show_axes([false, false])
                    .show_grid([true, true])
                    .allow_drag(false)
                    .allow_zoom(false)
                    .allow_scroll(false)
                    .allow_boxed_zoom(false)
                    .show_background(false)
                    .show(ui, |plot_ui| {
                        plot_ui.line(line);
                    });
            } else {
                // Stato spento / in attesa: griglia dark sottile senza assi bianchi centrali invasivi
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), plot_height),
                    Sense::hover(),
                );
                let painter = ui.painter();
                let grid_stroke = Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(0x1F, 0x45, 0x3E, 75),
                );

                let rows = 3;
                for r in 1..rows {
                    let y = rect.top() + rect.height() * (r as f32 / rows as f32);
                    painter.hline(rect.x_range(), y, grid_stroke);
                }
                let cols = 6;
                for c in 1..cols {
                    let x = rect.left() + rect.width() * (c as f32 / cols as f32);
                    painter.vline(x, rect.y_range(), grid_stroke);
                }

                painter.text(
                    Pos2::new(rect.center().x, rect.center().y),
                    Align2::CENTER_CENTER,
                    off_hint,
                    FontId::new(11.5, FontFamily::Proportional),
                    Color32::from_rgba_unmultiplied(0x82, 0xAA, 0xA2, 130),
                );
            }
        });

    toggle_expand
}
