use eframe::egui::{self, Color32, FontFamily, FontId, Key, RichText, Rounding, Stroke, Ui, Vec2};
use oxidescan_core::{ScanType, ValueType};

use crate::i18n::Language;
use crate::theme;

#[derive(Debug, Default)]
pub struct ScanControlsAction {
    pub search_triggered: bool,
    pub cancel_triggered: bool,
    pub undo_triggered: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn show_scan_controls(
    ui: &mut Ui,
    lang: Language,
    value_type: &mut ValueType,
    scan_type: &mut ScanType,
    hex_input: &mut bool,
    query_input: &mut String,
    secondary_input: &mut String,
    has_active_scan: bool,
    is_scanning: bool,
    can_undo: bool,
    progress_ratio: f32,
    shimmer_t: Option<f32>,
    telemetry_text: &str,
) -> ScanControlsAction {
    let mut action = ScanControlsAction::default();

    // Garantisce che `scan_type` sia sempre compatibile con `value_type` e lo stato della sessione
    let available_scan_types = ScanType::valid_types(*value_type, has_active_scan);
    if !available_scan_types.contains(scan_type) {
        *scan_type = available_scan_types[0];
    }

    let row_w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(row_w, 26.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
            // Altezza uniforme 26px per ComboBox, Hex, input valore e pulsanti Cerca/Annulla
            ui.spacing_mut().interact_size.y = 26.0;

            ui.label(
                RichText::new(lang.value_type())
                    .font(FontId::new(12.5, FontFamily::Proportional))
                    .color(theme::TEXT_MUTED),
            );

            ui.add_enabled_ui(!has_active_scan && !is_scanning, |ui| {
                egui::ComboBox::from_id_salt("value_type_combo")
                    .width(108.0)
                    .selected_text(RichText::new(value_type.label()).color(theme::TEXT_PRIMARY))
                    .show_ui(ui, |ui| {
                        for &vt in ValueType::ALL {
                            if ui.selectable_value(value_type, vt, vt.label()).changed() {
                                let valid = ScanType::valid_types(*value_type, has_active_scan);
                                if !valid.contains(scan_type) {
                                    *scan_type = valid[0];
                                }
                            }
                        }
                    });
            });

            ui.add_space(4.0);

            ui.label(
                RichText::new(lang.scan_type())
                    .font(FontId::new(12.5, FontFamily::Proportional))
                    .color(theme::TEXT_MUTED),
            );

            let available_scan_types = ScanType::valid_types(*value_type, has_active_scan);
            ui.add_enabled_ui(!is_scanning, |ui| {
                egui::ComboBox::from_id_salt("scan_type_combo")
                    .width(138.0)
                    .selected_text(
                        RichText::new(lang.scan_type_label(*scan_type)).color(theme::TEXT_PRIMARY),
                    )
                    .show_ui(ui, |ui| {
                        for &st in available_scan_types {
                            ui.selectable_value(scan_type, st, lang.scan_type_label(st));
                        }
                    });
            });

            // Pulsante toggle compatto "Hex" allineato in altezza con gli altri controlli
            let hex_fill = if *hex_input {
                Color32::from_rgba_unmultiplied(0x14, 0xE8, 0x9E, 45)
            } else {
                theme::BG_INPUT
            };
            let hex_border = if *hex_input {
                theme::ACCENT_CYAN
            } else {
                theme::BORDER_SUBTLE
            };
            let hex_text_col = if *hex_input {
                theme::ACCENT_CYAN
            } else {
                theme::TEXT_MUTED
            };
            if ui
                .add_enabled(
                    !is_scanning,
                    egui::Button::new(
                        RichText::new("Hex")
                            .font(FontId::new(12.0, FontFamily::Monospace))
                            .color(hex_text_col),
                    )
                    .fill(hex_fill)
                    .stroke(Stroke::new(1.0_f32, hex_border))
                    .rounding(Rounding::same(6.0))
                    .min_size(Vec2::new(40.0, 26.0)),
                )
                .on_hover_text(lang.hex_tooltip())
                .clicked()
            {
                *hex_input = !*hex_input;
            }

            let show_undo = can_undo && !is_scanning;
            let undo_w = if show_undo { 68.0 } else { 0.0 };
            let search_btn_w = 76.0;
            let reserved_right = search_btn_w + undo_w + if show_undo { 14.0 } else { 8.0 };
            let input_area_w = (ui.available_width() - reserved_right).max(80.0);

            if scan_type.requires_target_value() {
                if scan_type.requires_secondary_value() {
                    let half_w = ((input_area_w - 6.0) * 0.5).max(40.0);
                    egui::Frame::none()
                        .fill(theme::BG_INPUT)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(6.0, 3.5))
                        .show(ui, |ui| {
                            let resp = ui.add_sized(
                                Vec2::new(half_w - 12.0, 19.0),
                                egui::TextEdit::singleline(query_input)
                                    .frame(false)
                                    .hint_text("Min"),
                            );
                            if !is_scanning
                                && resp.lost_focus()
                                && ui.input(|i| i.key_pressed(Key::Enter))
                            {
                                action.search_triggered = true;
                            }
                        });

                    egui::Frame::none()
                        .fill(theme::BG_INPUT)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(6.0, 3.5))
                        .show(ui, |ui| {
                            let resp = ui.add_sized(
                                Vec2::new(half_w - 12.0, 19.0),
                                egui::TextEdit::singleline(secondary_input)
                                    .frame(false)
                                    .hint_text("Max"),
                            );
                            if !is_scanning
                                && resp.lost_focus()
                                && ui.input(|i| i.key_pressed(Key::Enter))
                            {
                                action.search_triggered = true;
                            }
                        });
                } else {
                    egui::Frame::none()
                        .fill(theme::BG_INPUT)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 3.5))
                        .show(ui, |ui| {
                            ui.set_width(input_area_w - 16.0);
                            ui.horizontal(|ui| {
                                let text_w = (ui.available_width() - 22.0).max(40.0);
                                let hint = match *value_type {
                                    ValueType::ByteArray => "DE AD BE EF",
                                    ValueType::Utf8String => lang.text_input_hint(),
                                    ValueType::Boolean => "true / false",
                                    _ if *hex_input => "0x64",
                                    _ => lang.value_input_hint(),
                                };
                                let resp = ui.add_sized(
                                    Vec2::new(text_w, 19.0),
                                    egui::TextEdit::singleline(query_input)
                                        .frame(false)
                                        .hint_text(hint),
                                );
                                if !is_scanning
                                    && resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                {
                                    action.search_triggered = true;
                                }
                                theme::paint_search_icon(ui);
                            });
                        });
                }
            } else {
                ui.allocate_space(Vec2::new(input_area_w, 26.0));
            }

            if is_scanning {
                let cancel_btn = egui::Button::new(
                    RichText::new(lang.cancel_scan())
                        .font(FontId::new(13.0, FontFamily::Proportional))
                        .strong()
                        .color(theme::ACCENT_RED),
                )
                .fill(Color32::from_rgba_unmultiplied(0xFF, 0x4D, 0x4D, 35))
                .stroke(Stroke::new(1.1_f32, theme::ACCENT_RED))
                .rounding(Rounding::same(6.0))
                .min_size(Vec2::new(search_btn_w, 26.0));

                if ui.add(cancel_btn).clicked() {
                    action.cancel_triggered = true;
                }
            } else {
                let search_btn = egui::Button::new(
                    RichText::new(lang.search())
                        .font(FontId::new(13.0, FontFamily::Proportional))
                        .color(theme::TEXT_PRIMARY),
                )
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .rounding(Rounding::same(6.0))
                .min_size(Vec2::new(search_btn_w, 26.0));

                if ui.add(search_btn).clicked() {
                    action.search_triggered = true;
                }
            }

            if show_undo {
                let undo_btn = egui::Button::new(
                    RichText::new(lang.undo_scan())
                        .font(FontId::new(12.0, FontFamily::Proportional))
                        .color(theme::ACCENT_AMBER),
                )
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::ACCENT_AMBER))
                .rounding(Rounding::same(6.0))
                .min_size(Vec2::new(62.0, 26.0));

                if ui.add(undo_btn).clicked() {
                    action.undo_triggered = true;
                }
            }
        },
    );

    ui.add_space(5.0);

    theme::gradient_telemetry_bar(ui, progress_ratio, shimmer_t, telemetry_text);

    action
}
