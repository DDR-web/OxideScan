use std::collections::BTreeSet;

use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Key, LayerId, Order, Pos2, Rect, RichText, Rounding,
    Sense, Shape, Stroke, Ui, Vec2,
};
use egui_extras::{Column, TableBuilder};
use oxidescan_core::{ScanMatch, ValueTrend};

use crate::i18n::Language;
use crate::theme;

#[derive(Debug, Default, Clone)]
pub struct ResultsSelectionState {
    pub selected: BTreeSet<usize>,
    pub anchor: Option<usize>,
    pub marquee_start: Option<Pos2>,
    pub marquee_base: BTreeSet<usize>,
}

impl ResultsSelectionState {
    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.marquee_start = None;
        self.marquee_base.clear();
    }

    pub fn retain_valid(&mut self, len: usize) {
        self.selected.retain(|&idx| idx < len);
        if self.anchor.is_some_and(|a| a >= len) {
            self.anchor = None;
        }
    }

    pub fn apply_row_click(&mut self, row_idx: usize, ctrl: bool, shift: bool) {
        if shift {
            let start_anchor = self.anchor.unwrap_or(row_idx);
            let lo = start_anchor.min(row_idx);
            let hi = start_anchor.max(row_idx);
            if !ctrl {
                self.selected.clear();
            }
            for i in lo..=hi {
                self.selected.insert(i);
            }
            if self.anchor.is_none() {
                self.anchor = Some(row_idx);
            }
        } else if ctrl {
            if !self.selected.remove(&row_idx) {
                self.selected.insert(row_idx);
            }
            self.anchor = Some(row_idx);
        } else {
            self.selected.clear();
            self.selected.insert(row_idx);
            self.anchor = Some(row_idx);
        }
    }
}

#[derive(Debug, Default)]
pub struct ResultsTableAction {
    pub focused_index: Option<usize>,
    pub add_matches: Vec<ScanMatch>,
    pub copy_address: Option<usize>,
    pub toggle_expand_clicked: bool,
}

/// Raggio di arrotondamento coerente per blocchi di righe selezionate contigue.
fn contiguous_row_rounding(row_idx: usize, selected: &BTreeSet<usize>) -> Rounding {
    let prev_sel = row_idx > 0 && selected.contains(&(row_idx - 1));
    let next_sel = selected.contains(&(row_idx + 1));
    let r = 6.0;
    Rounding {
        nw: if prev_sel { 0.0 } else { r },
        ne: if prev_sel { 0.0 } else { r },
        sw: if next_sel { 0.0 } else { r },
        se: if next_sel { 0.0 } else { r },
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_results_table(
    ui: &mut Ui,
    lang: Language,
    matches: &[ScanMatch],
    total_found: usize,
    selection: &mut ResultsSelectionState,
    is_expanded: bool,
    available_height: f32,
) -> ResultsTableAction {
    let mut action = ResultsTableAction::default();
    selection.retain_valid(matches.len());

    egui::Frame::none()
        .fill(theme::BG_PANEL)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(10.0, 7.0))
        .show(ui, |ui| {
            let inner_h = (available_height - 14.0).max(80.0);
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);
            let panel_rect = ui.max_rect();

            // Ctrl+A seleziona tutti i risultati visibili se il cursore è sulla tabella risultati
            let typing = ui.ctx().wants_keyboard_input();
            let pointer_in_panel = ui
                .input(|i| i.pointer.hover_pos())
                .is_none_or(|p| panel_rect.contains(p));
            if !typing
                && pointer_in_panel
                && !matches.is_empty()
                && ui.input(|i| i.modifiers.ctrl && i.key_pressed(Key::A))
            {
                selection.selected = (0..matches.len()).collect();
                selection.anchor = Some(0);
            }

            // Barra intestazione superiore perfettamente allineata verticalmente su una sola riga
            let header_w = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(header_w, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(format!("{}: {}", lang.found_label(), total_found))
                            .font(FontId::new(13.0, FontFamily::Monospace))
                            .strong()
                            .color(theme::ACCENT_CYAN),
                    );

                    if !selection.selected.is_empty() {
                        ui.add_space(6.0);
                        let sel_count = selection.selected.len();
                        ui.scope(|ui| {
                            ui.spacing_mut().button_padding = Vec2::new(8.0, 2.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lang.add_selected_to_cheat_list(sel_count))
                                            .size(11.5)
                                            .strong()
                                            .color(theme::TEXT_DARK),
                                    )
                                    .fill(theme::ACCENT_EMERALD)
                                    .stroke(Stroke::new(1.0_f32, theme::ACCENT_CYAN))
                                    .rounding(Rounding::same(5.0))
                                    .min_size(Vec2::new(0.0, 20.0)),
                                )
                                .on_hover_text(lang.add_selected_tooltip())
                                .clicked()
                            {
                                for &idx in &selection.selected {
                                    if let Some(m) = matches.get(idx) {
                                        action.add_matches.push(m.clone());
                                    }
                                }
                            }
                        });
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::section_expand_button(ui, is_expanded, lang.expand_tooltip())
                            .clicked()
                        {
                            action.toggle_expand_clicked = true;
                        }
                    });
                },
            );

            ui.separator();

            if matches.is_empty() {
                selection.marquee_start = None;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(16.0, 0.0);
                    for title in [
                        lang.col_address(),
                        lang.col_type(),
                        lang.col_value(),
                        lang.col_previous(),
                    ] {
                        ui.label(
                            RichText::new(title)
                                .font(FontId::new(12.5, FontFamily::Proportional))
                                .color(theme::TEXT_MUTED),
                        );
                    }
                });

                let rem_rect = ui.available_rect_before_wrap();
                ui.painter().text(
                    rem_rect.center(),
                    Align2::CENTER_CENTER,
                    lang.empty_results_hint(),
                    FontId::new(12.5, FontFamily::Proportional),
                    theme::TEXT_MUTED,
                );
                return;
            }

            // Area del corpo tabella usata sia per il clipping degli sfondi a tutta riga sia per il marquee
            let table_area_rect = ui.available_rect_before_wrap();
            let body_clip_rect = Rect::from_min_max(
                Pos2::new(table_area_rect.left(), table_area_rect.top() + 22.0),
                Pos2::new(table_area_rect.right(), table_area_rect.bottom()),
            );
            let drag_body_rect = Rect::from_min_max(
                body_clip_rect.min,
                Pos2::new(
                    (body_clip_rect.right() - 14.0).max(body_clip_rect.left() + 40.0),
                    body_clip_rect.bottom(),
                ),
            );

            let (ptr_pos, ptr_pressed, ptr_down, ctrl_held, shift_held) = ui.input(|i| {
                (
                    i.pointer.interact_pos(),
                    i.pointer.primary_pressed(),
                    i.pointer.primary_down(),
                    i.modifiers.ctrl,
                    i.modifiers.shift,
                )
            });

            if ptr_pressed {
                if let Some(pos) = ptr_pos {
                    if drag_body_rect.contains(pos) {
                        selection.marquee_start = Some(pos);
                        selection.marquee_base = if ctrl_held {
                            selection.selected.clone()
                        } else {
                            BTreeSet::new()
                        };
                    }
                }
            }

            let active_marquee_rect = if ptr_down {
                if let (Some(start), Some(cur)) = (selection.marquee_start, ptr_pos) {
                    if (cur - start).length() > 6.0 {
                        Some(Rect::from_two_pos(start, cur).intersect(drag_body_rect))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                selection.marquee_start = None;
                selection.marquee_base.clear();
                None
            };

            let mut marquee_new_selected = if active_marquee_rect.is_some() {
                Some(selection.marquee_base.clone())
            } else {
                None
            };

            // Prenota un layer di sfondo con clip sull'INTERO corpo tabella PRIMA di TableBuilder:
            // così lo sfondo arrotondato copre TUTTE le colonne di TUTTE le righe selezionate,
            // illuminandosi in tempo reale sia durante il trascinamento sia dopo il rilascio!
            let table_bg_painter = ui.painter().with_clip_rect(body_clip_rect);
            let bg_layer_slot = table_bg_painter.add(Shape::Noop);

            let mut visible_rows: Vec<(usize, Rect, bool)> = Vec::new();
            let mut clicked_row: Option<usize> = None;
            let mut double_clicked_row: Option<usize> = None;
            let mut ctx_add_selected = false;
            let mut ctx_select_all = false;

            let scroll_h = (ui.available_height() - 24.0).max(36.0);
            let table = TableBuilder::new(ui)
                .striped(false)
                .resizable(false)
                .vscroll(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(126.0)) // Address
                .column(Column::exact(68.0)) // Type
                .column(Column::remainder().at_least(65.0)) // Value
                .column(Column::exact(72.0)) // Previous
                .column(Column::exact(36.0)) // Trend arrows
                .min_scrolled_height(0.0)
                .max_scroll_height(scroll_h);

            table
                .header(22.0, |mut header| {
                    for title in [
                        lang.col_address(),
                        lang.col_type(),
                        lang.col_value(),
                        lang.col_previous(),
                        "",
                    ] {
                        header.col(|ui| {
                            ui.label(
                                RichText::new(title)
                                    .font(FontId::new(12.5, FontFamily::Proportional))
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    }
                })
                .body(|body| {
                    body.rows(24.0, matches.len(), |mut row| {
                        let row_idx = row.index();
                        let item = &matches[row_idx];
                        let mut row_bounds: Option<Rect> = None;
                        let mut row_hovered = false;

                        let mut track_cell = |r: &egui::Response| {
                            row_bounds = Some(match row_bounds {
                                Some(b) => b.union(r.rect),
                                None => r.rect,
                            });
                            if r.hovered() {
                                row_hovered = true;
                            }
                            if r.clicked() && active_marquee_rect.is_none() {
                                clicked_row = Some(row_idx);
                            }
                            if r.double_clicked() {
                                double_clicked_row = Some(row_idx);
                            }
                            r.context_menu(|ui| {
                                let label = if selection.selected.len() > 1
                                    && selection.selected.contains(&row_idx)
                                {
                                    format!(
                                        "{} ({})",
                                        lang.ctx_add_to_cheat_list(),
                                        selection.selected.len()
                                    )
                                } else {
                                    lang.ctx_add_to_cheat_list().to_string()
                                };
                                if ui.button(label).clicked() {
                                    if !selection.selected.contains(&row_idx) {
                                        selection.selected.clear();
                                        selection.selected.insert(row_idx);
                                    }
                                    ctx_add_selected = true;
                                    ui.close_menu();
                                }
                                if ui.button(lang.ctx_select_all()).clicked() {
                                    ctx_select_all = true;
                                    ui.close_menu();
                                }
                                if ui.button(lang.ctx_track_in_plot()).clicked() {
                                    action.focused_index = Some(row_idx);
                                    ui.close_menu();
                                }
                                if ui.button(lang.ctx_copy_address()).clicked() {
                                    action.copy_address = Some(item.address);
                                    ui.close_menu();
                                }
                            });
                        };

                        // Col 1: Indirizzo esadecimale
                        let (_, resp_addr) = row.col(|ui| {
                            let addr_text = format!("0x{:X}", item.address);
                            let r = ui.add(
                                egui::Label::new(
                                    RichText::new(addr_text)
                                        .font(FontId::new(12.5, FontFamily::Monospace))
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .sense(Sense::click()),
                            );
                            track_cell(&r);
                        });

                        // Col 2: Tipo dato
                        let (_, resp_type) = row.col(|ui| {
                            let r = ui.add(
                                egui::Label::new(
                                    RichText::new(item.current.value_type().label())
                                        .font(FontId::new(11.5, FontFamily::Proportional))
                                        .color(theme::TEXT_MUTED),
                                )
                                .sense(Sense::click()),
                            );
                            track_cell(&r);
                        });

                        // Col 3: Valore attuale
                        let (_, resp_val) = row.col(|ui| {
                            let val_str = item.current.to_string();
                            let r = ui.add(
                                egui::Label::new(
                                    RichText::new(val_str)
                                        .font(FontId::new(13.0, FontFamily::Monospace))
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .sense(Sense::click()),
                            );
                            track_cell(&r);
                        });

                        // Col 4: Valore precedente
                        let (_, resp_prev) = row.col(|ui| {
                            let prev_str = item
                                .previous
                                .as_ref()
                                .map(|p| p.to_string())
                                .unwrap_or_else(|| "-".to_string());
                            let r = ui.add(
                                egui::Label::new(
                                    RichText::new(prev_str)
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .color(theme::TEXT_MUTED),
                                )
                                .sense(Sense::click()),
                            );
                            track_cell(&r);
                        });

                        // Col 5: Frecce vettoriali ↑ / ↓
                        let (_, resp_trend) = row.col(|ui| {
                            let trend = item.trend();
                            let up_color = match trend {
                                ValueTrend::Increased => theme::ACCENT_EMERALD,
                                _ => Color32::from_rgba_unmultiplied(0x14, 0xE8, 0x9E, 65),
                            };
                            let down_color = match trend {
                                ValueTrend::Decreased => theme::ACCENT_RED,
                                _ => Color32::from_rgba_unmultiplied(0xFF, 0x4D, 0x4D, 65),
                            };
                            theme::paint_trend_arrows(ui, up_color, down_color);
                        });

                        for r in [&resp_addr, &resp_type, &resp_val, &resp_prev, &resp_trend] {
                            track_cell(r);
                        }

                        if let Some(rb) = row_bounds {
                            let full_row_rect = Rect::from_min_max(
                                Pos2::new(drag_body_rect.left(), rb.top()),
                                Pos2::new(drag_body_rect.right(), rb.bottom()),
                            );
                            if let (Some(sel_rect), Some(ref mut new_sel)) =
                                (active_marquee_rect, &mut marquee_new_selected)
                            {
                                if full_row_rect.intersects(sel_rect) {
                                    new_sel.insert(row_idx);
                                    if selection.anchor.is_none() {
                                        selection.anchor = Some(row_idx);
                                    }
                                }
                            }
                            visible_rows.push((row_idx, full_row_rect, row_hovered));
                        }
                    });
                });

            // Aggiorna la selezione prima di dipingere gli sfondi -> illuminazione istantanea 0ms!
            if let Some(new_sel) = marquee_new_selected {
                selection.selected = new_sel;
            }
            if ctx_select_all {
                selection.selected = (0..matches.len()).collect();
                selection.anchor = Some(0);
            }
            if let Some(idx) = clicked_row {
                selection.apply_row_click(idx, ctrl_held, shift_held);
                action.focused_index = Some(idx);
            }

            // Dipinge righe alternate, hover fluido e selezione arrotondata a TUTTA LARGHEZZA
            let mut bg_shapes = Vec::with_capacity(visible_rows.len());
            for (row_idx, full_rect, hovered) in visible_rows {
                if selection.selected.contains(&row_idx) {
                    let rounding = contiguous_row_rounding(row_idx, &selection.selected);
                    bg_shapes.push(Shape::rect_filled(
                        full_rect,
                        rounding,
                        theme::BG_ROW_SELECTED,
                    ));
                } else if hovered {
                    bg_shapes.push(Shape::rect_filled(
                        full_rect,
                        Rounding::same(5.0),
                        theme::BG_ROW_HOVER,
                    ));
                } else if row_idx % 2 == 1 {
                    bg_shapes.push(Shape::rect_filled(
                        full_rect,
                        Rounding::same(4.0),
                        Color32::from_rgba_unmultiplied(0x11, 0x28, 0x25, 135),
                    ));
                }
            }
            table_bg_painter.set(bg_layer_slot, Shape::Vec(bg_shapes));

            // Riquadro traslucido ambra sopra la tabella durante il trascinamento
            if let Some(sel_rect) = active_marquee_rect {
                let fg_painter = ui
                    .ctx()
                    .layer_painter(LayerId::new(Order::Foreground, ui.id().with("marquee")));
                fg_painter.rect(
                    sel_rect,
                    Rounding::same(5.0),
                    Color32::from_rgba_unmultiplied(0xFF, 0xAA, 0x33, 45),
                    Stroke::new(1.2_f32, theme::ACCENT_AMBER),
                );
            }

            if let Some(idx) = double_clicked_row {
                if selection.selected.len() > 1 && selection.selected.contains(&idx) {
                    for &sel_i in &selection.selected {
                        if let Some(m) = matches.get(sel_i) {
                            action.add_matches.push(m.clone());
                        }
                    }
                } else if let Some(m) = matches.get(idx) {
                    action.add_matches.push(m.clone());
                }
            }

            if ctx_add_selected {
                for &sel_i in &selection.selected {
                    if let Some(m) = matches.get(sel_i) {
                        action.add_matches.push(m.clone());
                    }
                }
            }
        });

    action
}
