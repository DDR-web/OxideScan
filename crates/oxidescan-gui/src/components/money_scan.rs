use std::collections::HashMap;

use eframe::egui::{
    self, Align, Color32, Key, Layout, Rect, RichText, Rounding, Shape, Stroke, Ui, Vec2,
};
use egui_extras::{Column, TableBuilder};
use oxidescan_core::{
    format_money_rate, format_money_value, parse_currency_input, MoneyBehavior, MoneyCandidate,
    MoneyScanMode, ValueType,
};

use crate::i18n::Language;
use crate::theme;

#[derive(Debug, Default)]
pub struct MoneyScanAction {
    pub start_scan: bool,
    pub cancel_scan: bool,
    pub toggle_pause_game: bool,
    pub toggle_watch_spend: bool,
    pub toggle_lock_order: bool,
    pub sort_now: bool,
    pub table_interacted: bool,
    pub refine_dropped: bool,
    pub refine_growing: bool,
    pub refine_unchanged: bool,
    pub refine_by_value: bool,
    pub reset_session: bool,
    pub write_candidate: Option<(usize, ValueType, f64, String)>,
    pub add_to_cheat_list: Option<MoneyCandidate>,
    pub copy_address: Option<usize>,
}

#[allow(clippy::too_many_arguments)]
pub fn show_money_scan_panel(
    ui: &mut Ui,
    lang: Language,
    has_process: bool,
    is_scanning: bool,
    is_game_paused: bool,
    mode: &mut MoneyScanMode,
    behavior: &mut MoneyBehavior,
    value_input: &mut String,
    include_cents: &mut bool,
    watch_for_spend: bool,
    order_locked: bool,
    table_filter: &mut String,
    progress_ratio: f32,
    shimmer_t: Option<f32>,
    telemetry_text: &str,
    status_banner: Option<&(String, bool)>,
    candidates: &[MoneyCandidate],
    quick_set_inputs: &mut HashMap<(usize, ValueType), String>,
) -> MoneyScanAction {
    let mut action = MoneyScanAction::default();

    // 1. Card Controlli Money Scan
    egui::Frame::none()
        .fill(theme::BG_PANEL)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Riga 1: Titolo + selettore modalità + pulsante opzionale Pausa Gioco
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    RichText::new(lang.money_scan_title())
                        .strong()
                        .size(14.5)
                        .color(theme::ACCENT_CYAN),
                );
                ui.add_space(4.0);

                for (m, label) in [
                    (MoneyScanMode::ApproxValue, lang.money_mode_approx()),
                    (MoneyScanMode::AutoDetectNoNumber, lang.money_mode_auto()),
                ] {
                    if mode_pill_button(ui, label, *mode == m, !is_scanning).clicked() {
                        *mode = m;
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (p_fill, p_border, p_text) = if is_game_paused {
                        (
                            Color32::from_rgba_unmultiplied(0xFF, 0xAA, 0x33, 55),
                            theme::ACCENT_AMBER,
                            theme::ACCENT_AMBER,
                        )
                    } else {
                        (theme::BG_INPUT, theme::BORDER_SUBTLE, theme::TEXT_PRIMARY)
                    };
                    let pause_btn = ui
                        .add_enabled(
                            has_process,
                            egui::Button::new(
                                RichText::new(lang.money_pause_game_btn(is_game_paused))
                                    .size(11.5)
                                    .strong()
                                    .color(if has_process {
                                        p_text
                                    } else {
                                        theme::TEXT_MUTED
                                    }),
                            )
                            .fill(p_fill)
                            .stroke(Stroke::new(1.1_f32, p_border))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(104.0, 24.0)),
                        )
                        .on_hover_text(lang.money_pause_game_tooltip(is_game_paused));
                    if pause_btn.clicked() {
                        action.toggle_pause_game = true;
                    }
                });
            });

            ui.add_space(3.0);
            ui.label(
                RichText::new(lang.money_scan_subtitle())
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
            );

            ui.add_space(8.0);

            // Riga 2: Comportamento valuta + centesimi (x100)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new(lang.money_behavior_label())
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                );

                for (b, label) in [
                    (MoneyBehavior::IncreasingFast, lang.money_behavior_growing()),
                    (
                        MoneyBehavior::DecreasingFast,
                        lang.money_behavior_decreasing(),
                    ),
                    (
                        MoneyBehavior::Fluctuating,
                        lang.money_behavior_fluctuating(),
                    ),
                    (MoneyBehavior::Steady, lang.money_behavior_steady()),
                ] {
                    if behavior_pill_button(ui, label, *behavior == b).clicked() {
                        *behavior = b;
                    }
                }

                if *mode == MoneyScanMode::ApproxValue {
                    ui.add_space(6.0);
                    ui.checkbox(include_cents, lang.money_include_cents())
                        .on_hover_text(lang.money_include_cents_tooltip());
                }
            });

            ui.add_space(8.0);

            // Riga 3: Input valore approssimativo (o hint modalità automatica) + CTA Start/Stop
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    let cta_w = 148.0;
                    let narrow_w = if *mode == MoneyScanMode::ApproxValue
                        && !candidates.is_empty()
                        && !is_scanning
                    {
                        118.0
                    } else {
                        0.0
                    };
                    let right_reserve =
                        cta_w + if narrow_w > 0.0 { narrow_w + 8.0 } else { 0.0 } + 12.0;

                    if *mode == MoneyScanMode::ApproxValue {
                        let input_w = (ui.available_width() - right_reserve).max(160.0);
                        egui::Frame::none()
                            .fill(theme::BG_INPUT)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                            .show(ui, |ui| {
                                ui.set_width((input_w - 20.0).max(120.0));
                                ui.horizontal(|ui| {
                                    let edit = ui.add_enabled(
                                        !is_scanning,
                                        egui::TextEdit::singleline(value_input)
                                            .frame(false)
                                            .desired_width((ui.available_width() - 145.0).max(80.0))
                                            .hint_text(lang.money_input_hint()),
                                    );
                                    if edit.lost_focus()
                                        && ui.input(|i| i.key_pressed(Key::Enter))
                                        && !is_scanning
                                        && has_process
                                    {
                                        action.start_scan = true;
                                    }

                                    // Anteprima live dell'intervallo calcolato
                                    if !value_input.trim().is_empty() {
                                        if let Ok(parsed) =
                                            parse_currency_input(value_input, *behavior)
                                        {
                                            let preview = format!(
                                                "[{} .. {}]",
                                                format_money_value(parsed.min),
                                                format_money_value(parsed.max)
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(preview)
                                                            .monospace()
                                                            .size(11.0)
                                                            .color(theme::ACCENT_CYAN),
                                                    );
                                                },
                                            );
                                        }
                                    }
                                });
                            });

                        if narrow_w > 0.0 {
                            let narrow_btn = ui.add(
                                egui::Button::new(
                                    RichText::new(lang.money_refine_narrow())
                                        .size(11.5)
                                        .color(theme::ACCENT_CYAN),
                                )
                                .fill(theme::BG_INPUT)
                                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                                .rounding(Rounding::same(6.0))
                                .min_size(Vec2::new(narrow_w, 30.0)),
                            );
                            if narrow_btn.clicked() {
                                action.refine_by_value = true;
                            }
                        }
                    } else {
                        let hint_w = (ui.available_width() - cta_w - 12.0).max(160.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(hint_w, 30.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.label(
                                    RichText::new(lang.money_auto_hint())
                                        .size(11.8)
                                        .color(theme::TEXT_MUTED),
                                );
                            },
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if is_scanning {
                            if theme::glow_action_button(
                                ui,
                                lang.money_stop_btn(),
                                Color32::from_rgb(0xC9, 0x3B, 0x3B),
                                theme::ACCENT_RED,
                                Color32::WHITE,
                                Vec2::new(cta_w, 30.0),
                                true,
                            )
                            .clicked()
                            {
                                action.cancel_scan = true;
                            }
                        } else if theme::glow_action_button(
                            ui,
                            lang.money_start_btn(),
                            Color32::from_rgb(0x16, 0xA8, 0x7A),
                            theme::ACCENT_EMERALD,
                            theme::TEXT_DARK,
                            Vec2::new(cta_w, 30.0),
                            has_process,
                        )
                        .clicked()
                        {
                            action.start_scan = true;
                        }
                    });
                },
            );

            ui.add_space(7.0);
            theme::gradient_telemetry_bar(ui, progress_ratio, shimmer_t, telemetry_text);
        });

    if is_game_paused {
        ui.add_space(4.0);
        egui::Frame::none()
            .fill(Color32::from_rgba_unmultiplied(0xFF, 0xAA, 0x33, 28))
            .stroke(Stroke::new(1.0_f32, theme::ACCENT_AMBER))
            .rounding(Rounding::same(6.0))
            .inner_margin(egui::Margin::symmetric(10.0, 4.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(lang.money_paused_banner())
                        .size(11.8)
                        .strong()
                        .color(theme::ACCENT_AMBER),
                );
            });
    }

    if let Some((msg, is_err)) = status_banner {
        ui.add_space(4.0);
        let col = if *is_err {
            theme::ACCENT_AMBER
        } else {
            theme::ACCENT_CYAN
        };
        ui.label(RichText::new(msg).size(11.8).color(col));
    }

    ui.add_space(6.0);

    // 2. Pannello Risultati Classificati & Raffinamento Live (occupa tutto lo spazio rimanente)
    let panel_h = ui.available_height().max(180.0);
    egui::Frame::none()
        .fill(theme::BG_PANEL)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height((panel_h - 18.0).max(160.0));

            // Barra superiore risultati + controlli raffinamento live
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                // Pallino live verde
                let dot_color = if !candidates.is_empty() && !is_scanning {
                    theme::ACCENT_EMERALD
                } else {
                    theme::TEXT_MUTED
                };
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 4.0, dot_color);

                ui.label(
                    RichText::new(lang.money_tracking_status(candidates.len()))
                        .strong()
                        .size(12.5)
                        .color(theme::ACCENT_CYAN),
                );
                if order_locked {
                    ui.label(
                        RichText::new(lang.money_order_paused_hint())
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );
                }

                if !candidates.is_empty() && !is_scanning {
                    ui.add_space(6.0);

                    // Toggle "Rileva Spesa" / "Watch for Spend"
                    let (ws_fill, ws_border, ws_text) = if watch_for_spend {
                        (
                            Color32::from_rgba_unmultiplied(0xFF, 0xAA, 0x33, 55),
                            theme::ACCENT_AMBER,
                            theme::ACCENT_AMBER,
                        )
                    } else {
                        (theme::BG_INPUT, theme::BORDER_SUBTLE, theme::TEXT_PRIMARY)
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.money_watch_spend_btn())
                                    .size(11.3)
                                    .strong()
                                    .color(ws_text),
                            )
                            .fill(ws_fill)
                            .stroke(Stroke::new(1.1_f32, ws_border))
                            .rounding(Rounding::same(5.0))
                            .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .on_hover_text(lang.money_watch_spend_tooltip())
                        .clicked()
                    {
                        action.toggle_watch_spend = true;
                    }

                    if compact_refine_button(ui, lang.money_refine_dropped(), theme::ACCENT_AMBER)
                        .clicked()
                    {
                        action.refine_dropped = true;
                    }
                    if compact_refine_button(ui, lang.money_refine_growing(), theme::ACCENT_EMERALD)
                        .clicked()
                    {
                        action.refine_growing = true;
                    }
                    if compact_refine_button(ui, lang.money_refine_unchanged(), theme::TEXT_MUTED)
                        .clicked()
                    {
                        action.refine_unchanged = true;
                    }

                    // Filtro live istantaneo su TUTTI i candidati (es. scrivi "999" o "102")
                    let filter_edit = ui.add(
                        egui::TextEdit::singleline(table_filter)
                            .desired_width(118.0)
                            .hint_text(lang.money_table_filter_hint()),
                    );
                    if filter_edit.has_focus() {
                        action.table_interacted = true;
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if compact_refine_button(ui, lang.money_reset_btn(), theme::ACCENT_RED)
                            .clicked()
                        {
                            action.reset_session = true;
                        }
                        if compact_refine_button(ui, lang.money_sort_now_btn(), theme::ACCENT_CYAN)
                            .clicked()
                        {
                            action.sort_now = true;
                        }
                        let (lk_fill, lk_border, lk_text) = if order_locked {
                            (
                                Color32::from_rgba_unmultiplied(0x00, 0xFF, 0xD0, 32),
                                theme::ACCENT_CYAN,
                                theme::ACCENT_CYAN,
                            )
                        } else {
                            (theme::BG_INPUT, theme::BORDER_SUBTLE, theme::TEXT_MUTED)
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(lang.money_lock_order_btn(order_locked))
                                        .size(11.0)
                                        .color(lk_text),
                                )
                                .fill(lk_fill)
                                .stroke(Stroke::new(1.0_f32, lk_border))
                                .rounding(Rounding::same(5.0))
                                .min_size(Vec2::new(0.0, 22.0)),
                            )
                            .on_hover_text(lang.money_lock_order_tooltip())
                            .clicked()
                        {
                            action.toggle_lock_order = true;
                        }
                    });
                }
            });

            ui.add_space(6.0);

            if candidates.is_empty() {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), ui.available_height().max(80.0)),
                    Layout::centered_and_justified(egui::Direction::TopDown),
                    |ui| {
                        ui.label(
                            RichText::new(lang.money_empty_hint())
                                .size(12.2)
                                .color(theme::TEXT_MUTED),
                        );
                    },
                );
                return;
            }

            let filter_q = table_filter
                .trim()
                .to_ascii_lowercase()
                .replace([',', '.', ' '], "");
            let filtered_indices: Vec<usize> = if filter_q.is_empty() {
                (0..candidates.len().min(2000)).collect()
            } else {
                candidates
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| {
                        let raw_int = format!("{}", c.current_value.round() as i64);
                        let fmt_val = format_money_value(c.current_value)
                            .to_ascii_lowercase()
                            .replace([',', '.'], "");
                        let addr_hex = format!("0x{:x}", c.address);
                        raw_int.contains(&filter_q)
                            || fmt_val.contains(&filter_q)
                            || addr_hex.contains(&filter_q)
                    })
                    .map(|(i, _)| i)
                    .take(2000)
                    .collect()
            };

            let visible_count = filtered_indices.len();
            let table_h = ui.available_height().max(80.0);
            let header_h = 22.0;
            let row_h = 28.0;

            let full_table_rect = ui.available_rect_before_wrap();
            let body_clip_rect = Rect::from_min_max(
                egui::pos2(full_table_rect.left(), full_table_rect.top() + header_h),
                full_table_rect.max,
            );
            let bg_painter = ui.painter().with_clip_rect(body_clip_rect);
            let bg_slot = bg_painter.add(Shape::Noop);
            let mut bg_shapes: Vec<Shape> = Vec::with_capacity(visible_count.min(40));
            let pointer_pos = ui.input(|i| i.pointer.hover_pos());
            // Congela automaticamente il riordino delle righe quando il mouse è sopra la tabella!
            if pointer_pos
                .map(|p| full_table_rect.contains(p))
                .unwrap_or(false)
            {
                action.table_interacted = true;
            }

            TableBuilder::new(ui)
                .id_salt("money_scan_candidates_table")
                .striped(false)
                .vscroll(true)
                .min_scrolled_height(0.0)
                .max_scroll_height(table_h)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(126.0)) // Confidence + badge
                .column(Column::exact(118.0)) // Address
                .column(Column::exact(96.0)) // Type
                .column(Column::exact(126.0)) // Live Value
                .column(Column::exact(112.0)) // Rate / Drop
                .column(Column::remainder().at_least(195.0)) // Quick Edit + Cheat List
                .header(header_h, |mut header| {
                    for label in [
                        lang.money_col_match(),
                        lang.col_address(),
                        lang.col_type(),
                        lang.col_value(),
                        lang.money_col_rate(),
                        lang.money_col_actions(),
                    ] {
                        header.col(|ui| {
                            ui.label(RichText::new(label).size(11.5).color(theme::TEXT_MUTED));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, visible_count, |mut row| {
                        let idx = row.index();
                        let cand = &candidates[filtered_indices[idx]];
                        let mut row_y_range: Option<(f32, f32)> = None;

                        // Col 1: Confidence bar + SPEND badge
                        row.col(|ui| {
                            let r = ui.max_rect();
                            row_y_range = Some((r.top(), r.bottom()));

                            let conf_col =
                                if cand.spend_drop_detected.is_some() || cand.confidence >= 80 {
                                    theme::ACCENT_EMERALD
                                } else if cand.confidence >= 55 {
                                    theme::ACCENT_CYAN
                                } else {
                                    theme::ACCENT_AMBER
                                };

                            egui::Frame::none()
                                .fill(Color32::from_rgba_unmultiplied(
                                    conf_col.r(),
                                    conf_col.g(),
                                    conf_col.b(),
                                    32,
                                ))
                                .stroke(Stroke::new(1.0_f32, conf_col))
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(6.0, 1.5))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("{}%", cand.confidence))
                                            .monospace()
                                            .strong()
                                            .size(11.2)
                                            .color(conf_col),
                                    );
                                });

                            if cand.spend_drop_detected.is_some() {
                                egui::Frame::none()
                                    .fill(Color32::from_rgba_unmultiplied(0xFF, 0xAA, 0x33, 45))
                                    .stroke(Stroke::new(1.0_f32, theme::ACCENT_AMBER))
                                    .rounding(Rounding::same(4.0))
                                    .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(lang.money_spend_badge())
                                                .strong()
                                                .size(10.0)
                                                .color(theme::ACCENT_AMBER),
                                        );
                                    });
                            } else if cand.likely_timer_or_fps {
                                ui.label(
                                    RichText::new(lang.money_timer_hint())
                                        .size(10.0)
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                        });

                        // Col 2: Indirizzo cliccabile per copia
                        row.col(|ui| {
                            let resp = ui.add(
                                egui::Label::new(
                                    RichText::new(format!("0x{:X}", cand.address))
                                        .monospace()
                                        .size(11.8)
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .sense(egui::Sense::click()),
                            );
                            if resp.clicked() {
                                action.copy_address = Some(cand.address);
                            }
                        });

                        // Col 3: Tipo (+ x100)
                        row.col(|ui| {
                            ui.label(
                                RichText::new(cand.type_display())
                                    .size(11.3)
                                    .color(theme::TEXT_MUTED),
                            );
                        });

                        // Col 4: Valore Live
                        row.col(|ui| {
                            ui.label(
                                RichText::new(format_money_value(cand.current_value))
                                    .monospace()
                                    .strong()
                                    .size(12.2)
                                    .color(theme::TEXT_PRIMARY),
                            );
                        });

                        // Col 5: Rate / Spend drop
                        row.col(|ui| {
                            if let Some(drop_amt) = cand.spend_drop_detected {
                                ui.label(
                                    RichText::new(format!("-{}", format_money_value(drop_amt)))
                                        .monospace()
                                        .strong()
                                        .size(11.5)
                                        .color(theme::ACCENT_AMBER),
                                );
                            } else {
                                let rate_col = if cand.rate_per_sec > 0.05 {
                                    theme::ACCENT_EMERALD
                                } else if cand.rate_per_sec < -0.05 {
                                    theme::ACCENT_RED
                                } else {
                                    theme::TEXT_MUTED
                                };
                                ui.label(
                                    RichText::new(format_money_rate(cand.rate_per_sec))
                                        .monospace()
                                        .size(11.3)
                                        .color(rate_col),
                                );
                            }
                        });

                        // Col 6: Modifica rapida + Aggiungi alla Cheat List
                        row.col(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let entry_buf = quick_set_inputs
                                .entry((cand.address, cand.value_type))
                                .or_insert_with(|| format!("{:.0}", cand.current_value.round()));

                            let edit = ui.add(
                                egui::TextEdit::singleline(entry_buf)
                                    .desired_width(78.0)
                                    .font(egui::TextStyle::Monospace),
                            );
                            if edit.has_focus() {
                                action.table_interacted = true;
                            }
                            let enter_pressed =
                                edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));

                            let set_clicked = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lang.money_set_btn())
                                            .size(11.0)
                                            .strong()
                                            .color(theme::ACCENT_CYAN),
                                    )
                                    .fill(theme::BG_INPUT)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                                    .rounding(Rounding::same(5.0))
                                    .min_size(Vec2::new(40.0, 21.0)),
                                )
                                .clicked();

                            if enter_pressed || set_clicked {
                                action.write_candidate = Some((
                                    cand.address,
                                    cand.value_type,
                                    cand.scale,
                                    entry_buf.clone(),
                                ));
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("+ Cheat List")
                                            .size(11.0)
                                            .strong()
                                            .color(theme::TEXT_DARK),
                                    )
                                    .fill(theme::ACCENT_EMERALD)
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(5.0))
                                    .min_size(Vec2::new(72.0, 21.0)),
                                )
                                .clicked()
                            {
                                action.add_to_cheat_list = Some(cand.clone());
                            }
                        });

                        if let Some((y_top, y_bot)) = row_y_range {
                            let row_rect = Rect::from_min_max(
                                egui::pos2(full_table_rect.left() + 1.0, y_top),
                                egui::pos2(full_table_rect.right() - 1.0, y_bot),
                            );
                            let hovered =
                                pointer_pos.map(|p| row_rect.contains(p)).unwrap_or(false);
                            if cand.spend_drop_detected.is_some() {
                                bg_shapes.push(Shape::rect_filled(
                                    row_rect,
                                    Rounding::same(5.0),
                                    Color32::from_rgba_unmultiplied(0xFF, 0xAA, 0x33, 24),
                                ));
                            } else if hovered {
                                bg_shapes.push(Shape::rect_filled(
                                    row_rect,
                                    Rounding::same(5.0),
                                    theme::BG_ROW_HOVER,
                                ));
                            } else if idx % 2 == 1 {
                                bg_shapes.push(Shape::rect_filled(
                                    row_rect,
                                    Rounding::ZERO,
                                    Color32::from_rgba_unmultiplied(0x12, 0x29, 0x26, 95),
                                ));
                            }
                        }
                    });
                });

            bg_painter.set(bg_slot, Shape::Vec(bg_shapes));
        });

    action
}

fn mode_pill_button(ui: &mut Ui, label: &str, selected: bool, enabled: bool) -> egui::Response {
    let fill = if selected {
        theme::BG_ROW_SELECTED
    } else {
        theme::BG_INPUT
    };
    let border = if selected {
        theme::ACCENT_CYAN
    } else {
        theme::BORDER_SUBTLE
    };
    let text_col = if selected {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_MUTED
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).size(11.5).strong().color(text_col))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, border))
            .rounding(Rounding::same(6.0))
            .min_size(Vec2::new(0.0, 24.0)),
    )
}

fn behavior_pill_button(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let fill = if selected {
        Color32::from_rgba_unmultiplied(0x00, 0xFF, 0xD0, 28)
    } else {
        theme::BG_INPUT
    };
    let border = if selected {
        theme::ACCENT_CYAN
    } else {
        theme::BORDER_SUBTLE
    };
    let text_col = if selected {
        theme::ACCENT_CYAN
    } else {
        theme::TEXT_MUTED
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(11.2).color(text_col))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, border))
            .rounding(Rounding::same(5.0))
            .min_size(Vec2::new(0.0, 22.0)),
    )
}

fn compact_refine_button(ui: &mut Ui, label: &str, accent: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(11.2).color(accent))
            .fill(theme::BG_INPUT)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .rounding(Rounding::same(5.0))
            .min_size(Vec2::new(0.0, 22.0)),
    )
}
