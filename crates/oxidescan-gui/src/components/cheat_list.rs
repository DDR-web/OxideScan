use std::collections::BTreeSet;

use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Key, LayerId, Order, Pos2, Rect, RichText, Rounding,
    Sense, Shape, Stroke, Ui, Vec2,
};
use egui_extras::{Column, TableBuilder};
use oxidescan_core::ValueType;

use crate::i18n::Language;
use crate::theme;

#[derive(Debug, Clone)]
pub struct CheatEntry {
    pub id: u64,
    pub active: bool,
    pub description: String,
    pub address: usize,
    pub value_type: ValueType,
    pub value_text: String,
    pub value_dirty: bool,
    pub hotkey: String,
    pub accent_cyan: bool,
}

#[derive(Debug, Default, Clone)]
pub struct CheatSelectionState {
    pub selected_ids: BTreeSet<u64>,
    pub anchor_idx: Option<usize>,
    pub marquee_start: Option<Pos2>,
    pub marquee_base: BTreeSet<u64>,
    pub bulk_value_input: String,
}

impl CheatSelectionState {
    pub fn retain_valid(&mut self, entries: &[CheatEntry]) {
        self.selected_ids
            .retain(|id| entries.iter().any(|e| e.id == *id));
        if self.anchor_idx.is_some_and(|a| a >= entries.len()) {
            self.anchor_idx = None;
        }
    }

    pub fn apply_row_click(
        &mut self,
        row_idx: usize,
        entries: &[CheatEntry],
        ctrl: bool,
        shift: bool,
    ) {
        let Some(entry) = entries.get(row_idx) else {
            return;
        };
        if shift {
            let start = self.anchor_idx.unwrap_or(row_idx);
            let lo = start.min(row_idx);
            let hi = start.max(row_idx);
            if !ctrl {
                self.selected_ids.clear();
            }
            for e in &entries[lo..=hi] {
                self.selected_ids.insert(e.id);
            }
            if self.anchor_idx.is_none() {
                self.anchor_idx = Some(row_idx);
            }
        } else if ctrl {
            if !self.selected_ids.remove(&entry.id) {
                self.selected_ids.insert(entry.id);
            }
            self.anchor_idx = Some(row_idx);
        } else {
            self.selected_ids.clear();
            self.selected_ids.insert(entry.id);
            self.anchor_idx = Some(row_idx);
        }
    }
}

#[derive(Debug, Default)]
pub struct CheatListAction {
    pub add_manual_requested: bool,
    pub clear_all_requested: bool,
    pub delete_entry_ids: Vec<u64>,
    pub toggled_any: bool,
    pub values_committed: Vec<(u64, usize, ValueType, String)>,
    pub editing_value_id: Option<u64>,
    pub copy_address: Option<usize>,
    pub toggle_expand_clicked: bool,
}

fn cheat_row_rounding(idx: usize, entries: &[CheatEntry], selected: &BTreeSet<u64>) -> Rounding {
    let prev_sel = idx > 0 && selected.contains(&entries[idx - 1].id);
    let next_sel = entries
        .get(idx + 1)
        .is_some_and(|e| selected.contains(&e.id));
    let r = 6.0;
    Rounding {
        nw: if prev_sel { 0.0 } else { r },
        ne: if prev_sel { 0.0 } else { r },
        sw: if next_sel { 0.0 } else { r },
        se: if next_sel { 0.0 } else { r },
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_cheat_list(
    ui: &mut Ui,
    lang: Language,
    entries: &mut [CheatEntry],
    selection: &mut CheatSelectionState,
    is_expanded: bool,
    available_height: f32,
) -> CheatListAction {
    let mut action = CheatListAction::default();
    selection.retain_valid(entries);

    let mut apply_header_bulk_value = false;

    egui::Frame::none()
        .fill(theme::BG_PANEL)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 6.0))
        .show(ui, |ui| {
            let inner_h = (available_height - 12.0).max(52.0);
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);

            let panel_rect = ui.max_rect();
            let typing = ui.ctx().wants_keyboard_input();
            let pointer_in_panel = ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|p| panel_rect.contains(p));

            // Ctrl+A quando il cursore è sulla Cheat List seleziona tutti gli indirizzi salvati
            if !typing
                && pointer_in_panel
                && !entries.is_empty()
                && ui.input(|i| i.modifiers.ctrl && i.key_pressed(Key::A))
            {
                selection.selected_ids = entries.iter().map(|e| e.id).collect();
                selection.anchor_idx = Some(0);
            }

            // Tasto Canc/Delete elimina le righe selezionate quando non si sta scrivendo
            if !typing
                && !selection.selected_ids.is_empty()
                && ui.input(|i| i.key_pressed(Key::Delete))
            {
                action
                    .delete_entry_ids
                    .extend(selection.selected_ids.iter().copied());
            }

            // Header barra Cheat List allineato verticalmente al centro con selezione rapida e modifica di gruppo
            let header_w = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(header_w, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(lang.saved_addresses_title())
                            .font(FontId::new(14.0, FontFamily::Proportional))
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );

                    if !entries.is_empty() {
                        ui.add_space(6.0);
                        let all_selected = selection.selected_ids.len() == entries.len();
                        let sel_label = if all_selected {
                            lang.deselect_all_short()
                        } else {
                            lang.select_all_short()
                        };
                        ui.scope(|ui| {
                            ui.spacing_mut().button_padding = Vec2::new(7.0, 2.0);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(sel_label).size(11.5).color(
                                        if all_selected {
                                            theme::ACCENT_CYAN
                                        } else {
                                            theme::TEXT_PRIMARY
                                        },
                                    ))
                                    .fill(if all_selected {
                                        theme::BG_ROW_SELECTED
                                    } else {
                                        theme::BG_INPUT
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if all_selected {
                                            theme::ACCENT_CYAN
                                        } else {
                                            theme::BORDER_SUBTLE
                                        },
                                    ))
                                    .rounding(Rounding::same(5.0))
                                    .min_size(Vec2::new(0.0, 20.0)),
                                )
                                .clicked()
                            {
                                if all_selected {
                                    selection.selected_ids.clear();
                                    selection.anchor_idx = None;
                                } else {
                                    selection.selected_ids = entries.iter().map(|e| e.id).collect();
                                    selection.anchor_idx = Some(0);
                                }
                            }
                        });

                        // Modifica valore in blocco quando 2+ righe sono selezionate
                        if selection.selected_ids.len() >= 2 {
                            ui.add_space(4.0);
                            egui::Frame::none()
                                .fill(theme::BG_INPUT)
                                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(6.0, 1.5))
                                .show(ui, |ui| {
                                    let resp = ui.add_sized(
                                        Vec2::new(92.0, 16.0),
                                        egui::TextEdit::singleline(&mut selection.bulk_value_input)
                                            .frame(false)
                                            .font(FontId::new(12.0, FontFamily::Monospace))
                                            .hint_text(lang.bulk_value_hint()),
                                    );
                                    if resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(Key::Enter))
                                        && !selection.bulk_value_input.trim().is_empty()
                                    {
                                        apply_header_bulk_value = true;
                                    }
                                });

                            ui.scope(|ui| {
                                ui.spacing_mut().button_padding = Vec2::new(7.0, 2.0);
                                let apply_txt = format!(
                                    "{} ({})",
                                    lang.apply_bulk_btn(),
                                    selection.selected_ids.len()
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(apply_txt)
                                                .size(11.5)
                                                .strong()
                                                .color(theme::TEXT_DARK),
                                        )
                                        .fill(theme::ACCENT_EMERALD)
                                        .stroke(Stroke::new(1.0_f32, theme::ACCENT_CYAN))
                                        .rounding(Rounding::same(5.0))
                                        .min_size(Vec2::new(0.0, 20.0)),
                                    )
                                    .clicked()
                                    && !selection.bulk_value_input.trim().is_empty()
                                {
                                    apply_header_bulk_value = true;
                                }
                            });
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::section_expand_button(ui, is_expanded, lang.expand_tooltip())
                            .clicked()
                        {
                            action.toggle_expand_clicked = true;
                        }

                        ui.add_space(6.0);

                        if theme::trash_icon_button(ui, lang.clear_cheat_list_tooltip()).clicked() {
                            action.clear_all_requested = true;
                        }

                        ui.add_space(6.0);

                        if theme::plus_icon_button(ui, lang.add_manual_tooltip()).clicked() {
                            action.add_manual_requested = true;
                        }
                    });
                },
            );

            ui.separator();

            if entries.is_empty() {
                selection.marquee_start = None;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(24.0, 0.0);
                    for title in [
                        lang.col_active(),
                        lang.col_description(),
                        lang.col_address(),
                        lang.col_type(),
                        lang.col_value(),
                        lang.col_hotkey(),
                    ] {
                        ui.label(
                            RichText::new(title)
                                .font(FontId::new(12.0, FontFamily::Proportional))
                                .color(theme::TEXT_MUTED),
                        );
                    }
                });

                let rem_rect = ui.available_rect_before_wrap();
                if rem_rect.height() >= 18.0 {
                    ui.painter().text(
                        rem_rect.center(),
                        Align2::CENTER_CENTER,
                        lang.empty_cheat_list_hint(),
                        FontId::new(12.0, FontFamily::Proportional),
                        theme::TEXT_MUTED,
                    );
                }
                return;
            }

            let table_area_rect = ui.available_rect_before_wrap();
            let body_clip_rect = Rect::from_min_max(
                Pos2::new(table_area_rect.left(), table_area_rect.top() + 20.0),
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

            if ptr_pressed && !typing {
                if let Some(pos) = ptr_pos {
                    if drag_body_rect.contains(pos) {
                        selection.marquee_start = Some(pos);
                        selection.marquee_base = if ctrl_held {
                            selection.selected_ids.clone()
                        } else {
                            BTreeSet::new()
                        };
                    }
                }
            }

            let active_marquee_rect = if ptr_down && !typing {
                if let (Some(start), Some(cur)) = (selection.marquee_start, ptr_pos) {
                    if (cur - start).length() > 8.0 {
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

            // Layer di sfondo sull'intero corpo della Cheat List (mai tagliato alla prima colonna!)
            let table_bg_painter = ui.painter().with_clip_rect(body_clip_rect);
            let bg_layer_slot = table_bg_painter.add(Shape::Noop);

            let mut visible_rows: Vec<(usize, u64, Rect, bool)> = Vec::new();
            let mut clicked_row: Option<usize> = None;
            let mut ctx_select_all = false;
            let mut bulk_toggle_to: Option<(u64, bool)> = None;
            let mut bulk_value_commit: Option<(u64, String)> = None;

            let scroll_h = (ui.available_height() - 22.0).max(32.0);
            let table = TableBuilder::new(ui)
                .striped(false)
                .resizable(false)
                .vscroll(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(52.0)) // Freeze
                .column(Column::remainder().at_least(130.0)) // Description
                .column(Column::exact(126.0)) // Address
                .column(Column::exact(95.0)) // Type
                .column(Column::exact(118.0)) // Value
                .column(Column::exact(82.0)) // Hotkey (editable)
                .column(Column::exact(28.0)) // Delete row
                .min_scrolled_height(0.0)
                .max_scroll_height(scroll_h);

            table
                .header(20.0, |mut header| {
                    for title in [
                        lang.col_active(),
                        lang.col_description(),
                        lang.col_address(),
                        lang.col_type(),
                        lang.col_value(),
                        lang.col_hotkey(),
                        "",
                    ] {
                        header.col(|ui| {
                            ui.label(
                                RichText::new(title)
                                    .font(FontId::new(12.0, FontFamily::Proportional))
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    }
                })
                .body(|body| {
                    body.rows(28.0, entries.len(), |mut row| {
                        let idx = row.index();
                        let entry = &mut entries[idx];
                        let entry_id = entry.id;
                        let mut row_hovered = false;

                        let (_, r0) = row.col(|ui| {
                            let color = if entry.accent_cyan {
                                theme::ACCENT_CYAN
                            } else {
                                theme::ACCENT_EMERALD
                            };
                            if theme::pill_toggle(ui, &mut entry.active, color).changed() {
                                action.toggled_any = true;
                                bulk_toggle_to = Some((entry_id, entry.active));
                            }
                        });
                        if r0.hovered() {
                            row_hovered = true;
                        }
                        let mut row_bounds = r0.rect;

                        let (_, r1) = row.col(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut entry.description)
                                    .frame(false)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                        if r1.hovered() {
                            row_hovered = true;
                        }
                        row_bounds = row_bounds.union(r1.rect);

                        let (_, r2) = row.col(|ui| {
                            let r = ui.add(
                                egui::Label::new(
                                    RichText::new(format!("0x{:X}", entry.address))
                                        .font(FontId::new(12.5, FontFamily::Monospace))
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .sense(Sense::click()),
                            );
                            if r.hovered() {
                                row_hovered = true;
                            }
                            if r.clicked() && active_marquee_rect.is_none() {
                                clicked_row = Some(idx);
                            }
                            r.context_menu(|ui| {
                                if ui.button(lang.ctx_select_all()).clicked() {
                                    ctx_select_all = true;
                                    ui.close_menu();
                                }
                                if ui.button(lang.ctx_copy_address()).clicked() {
                                    action.copy_address = Some(entry.address);
                                    ui.close_menu();
                                }
                            });
                        });
                        if r2.hovered() {
                            row_hovered = true;
                        }
                        if r2.clicked() && active_marquee_rect.is_none() {
                            clicked_row = Some(idx);
                        }
                        row_bounds = row_bounds.union(r2.rect);

                        let (_, r3) = row.col(|ui| {
                            ui.spacing_mut().interact_size.y = 22.0;
                            egui::ComboBox::from_id_salt(("cheat_vt", entry.id))
                                .width(85.0)
                                .selected_text(RichText::new(entry.value_type.label()).size(12.0))
                                .show_ui(ui, |ui| {
                                    for &vt in ValueType::CONCRETE_TYPES {
                                        if ui
                                            .selectable_value(&mut entry.value_type, vt, vt.label())
                                            .changed()
                                        {
                                            action.values_committed.push((
                                                entry.id,
                                                entry.address,
                                                entry.value_type,
                                                entry.value_text.clone(),
                                            ));
                                        }
                                    }
                                });
                        });
                        if r3.hovered() {
                            row_hovered = true;
                        }
                        row_bounds = row_bounds.union(r3.rect);

                        let (_, r4) = row.col(|ui| {
                            egui::Frame::none()
                                .fill(theme::BG_INPUT)
                                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                .show(ui, |ui| {
                                    let resp = ui.add_sized(
                                        Vec2::new(98.0, 17.0),
                                        egui::TextEdit::singleline(&mut entry.value_text)
                                            .frame(false)
                                            .font(FontId::new(12.5, FontFamily::Monospace)),
                                    );
                                    if resp.changed() {
                                        entry.value_dirty = true;
                                    }
                                    if resp.has_focus() {
                                        action.editing_value_id = Some(entry.id);
                                        if ui.input(|i| i.key_pressed(Key::Escape)) {
                                            entry.value_dirty = false;
                                        }
                                    }
                                    if entry.value_dirty
                                        && (resp.lost_focus()
                                            || (resp.has_focus()
                                                && ui.input(|i| i.key_pressed(Key::Enter))))
                                    {
                                        entry.value_dirty = false;
                                        bulk_value_commit =
                                            Some((entry_id, entry.value_text.clone()));
                                    }
                                });
                        });
                        if r4.hovered() {
                            row_hovered = true;
                        }
                        row_bounds = row_bounds.union(r4.rect);

                        let (_, r5) = row.col(|ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgba_unmultiplied(0x3D, 0x2A, 0x10, 180))
                                .stroke(Stroke::new(1.0_f32, theme::ACCENT_AMBER))
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                .show(ui, |ui| {
                                    ui.add_sized(
                                        Vec2::new(66.0, 16.0),
                                        egui::TextEdit::singleline(&mut entry.hotkey)
                                            .frame(false)
                                            .font(FontId::new(11.5, FontFamily::Monospace))
                                            .text_color(theme::ACCENT_AMBER),
                                    );
                                });
                        });
                        if r5.hovered() {
                            row_hovered = true;
                        }
                        row_bounds = row_bounds.union(r5.rect);

                        let (_, r6) = row.col(|ui| {
                            if theme::delete_row_icon_button(ui, lang.delete_row_tooltip())
                                .clicked()
                            {
                                action.delete_entry_ids.push(entry.id);
                            }
                        });
                        if r6.hovered() {
                            row_hovered = true;
                        }
                        row_bounds = row_bounds.union(r6.rect);

                        let full_row_rect = Rect::from_min_max(
                            Pos2::new(drag_body_rect.left(), row_bounds.top()),
                            Pos2::new(drag_body_rect.right(), row_bounds.bottom()),
                        );
                        if let (Some(sel_rect), Some(ref mut new_sel)) =
                            (active_marquee_rect, &mut marquee_new_selected)
                        {
                            if full_row_rect.intersects(sel_rect) {
                                new_sel.insert(entry_id);
                                if selection.anchor_idx.is_none() {
                                    selection.anchor_idx = Some(idx);
                                }
                            }
                        }
                        visible_rows.push((idx, entry_id, full_row_rect, row_hovered));
                    });
                });

            if let Some(new_sel) = marquee_new_selected {
                selection.selected_ids = new_sel;
            }
            if ctx_select_all {
                selection.selected_ids = entries.iter().map(|e| e.id).collect();
                selection.anchor_idx = Some(0);
            }
            if let Some(idx) = clicked_row {
                selection.apply_row_click(idx, entries, ctrl_held, shift_held);
            }

            let mut bg_shapes = Vec::with_capacity(visible_rows.len());
            for (idx, entry_id, full_rect, hovered) in visible_rows {
                if selection.selected_ids.contains(&entry_id) {
                    let rounding = cheat_row_rounding(idx, entries, &selection.selected_ids);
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
                } else if idx % 2 == 1 {
                    bg_shapes.push(Shape::rect_filled(
                        full_rect,
                        Rounding::same(4.0),
                        Color32::from_rgba_unmultiplied(0x11, 0x28, 0x25, 135),
                    ));
                }
            }
            table_bg_painter.set(bg_layer_slot, Shape::Vec(bg_shapes));

            if let Some(sel_rect) = active_marquee_rect {
                let fg_painter = ui.ctx().layer_painter(LayerId::new(
                    Order::Foreground,
                    ui.id().with("cheat_marquee"),
                ));
                fg_painter.rect(
                    sel_rect,
                    Rounding::same(5.0),
                    Color32::from_rgba_unmultiplied(0xFF, 0xAA, 0x33, 45),
                    Stroke::new(1.2_f32, theme::ACCENT_AMBER),
                );
            }

            if let Some((src_id, new_state)) = bulk_toggle_to {
                if selection.selected_ids.len() > 1 && selection.selected_ids.contains(&src_id) {
                    for e in entries.iter_mut() {
                        if selection.selected_ids.contains(&e.id) {
                            e.active = new_state;
                        }
                    }
                }
            }

            if apply_header_bulk_value {
                let new_val = selection.bulk_value_input.trim().to_string();
                for e in entries.iter_mut() {
                    if selection.selected_ids.contains(&e.id) {
                        e.value_text = new_val.clone();
                        e.value_dirty = false;
                        action.values_committed.push((
                            e.id,
                            e.address,
                            e.value_type,
                            e.value_text.clone(),
                        ));
                    }
                }
            } else if let Some((src_id, new_val)) = bulk_value_commit {
                let apply_bulk =
                    selection.selected_ids.len() > 1 && selection.selected_ids.contains(&src_id);
                for e in entries.iter_mut() {
                    if e.id == src_id || (apply_bulk && selection.selected_ids.contains(&e.id)) {
                        e.value_text = new_val.clone();
                        e.value_dirty = false;
                        action.values_committed.push((
                            e.id,
                            e.address,
                            e.value_type,
                            e.value_text.clone(),
                        ));
                    }
                }
            }
        });

    action
}
