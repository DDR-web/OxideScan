use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Image, Key, Order, Pos2, Rect, RichText, Rounding,
    Sense, Stroke, Ui, Vec2,
};
use oxidescan_core::{format_bytes_volume, IconSource, ProcessInfo};

use crate::i18n::Language;
use crate::icon_cache::{paint_fallback_process_icon_at, FallbackIconKind, ProcessIconCache};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessPickerTab {
    #[default]
    AppsAndGames,
    AllProcesses,
}

#[derive(Debug, Clone)]
pub struct ProcessListEntry {
    pub info: ProcessInfo,
    pub display_name: Option<String>,
    pub icon: Option<IconSource>,
    pub is_game: bool,
    pub is_desktop_app: bool,
}

impl ProcessListEntry {
    pub fn primary_title(&self) -> &str {
        self.display_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.info.name)
    }

    pub fn header_label(&self) -> String {
        format!("{} [PID: {}]", self.primary_title(), self.info.pid)
    }

    pub fn fallback_kind(&self) -> FallbackIconKind {
        if self.is_game {
            FallbackIconKind::Game
        } else if self.is_desktop_app || self.info.is_user_app {
            FallbackIconKind::DesktopApp
        } else if self.info.is_terminal_or_shell() {
            FallbackIconKind::Terminal
        } else {
            FallbackIconKind::System
        }
    }

    pub fn is_in_apps_tab(&self) -> bool {
        self.is_game || self.is_desktop_app || self.info.is_user_app
    }

    /// Chiave di ordinamento: Giochi per primi (ordinati per RAM decrescente così `-Win64-Shipping.exe`
    /// compare SEMPRE prima del piccolo launcher stub!) -> App desktop -> Altre app -> Sistema.
    pub fn sort_rank(&self) -> (u8, std::cmp::Reverse<u64>, String, u32) {
        let tier = if self.is_game {
            0
        } else if self.is_desktop_app && self.icon.is_some() {
            1
        } else if self.is_desktop_app || self.info.is_user_app {
            2
        } else {
            3
        };
        let ram_rank = if tier == 0 { self.info.rss_bytes } else { 0 };
        (
            tier,
            std::cmp::Reverse(ram_rank),
            self.primary_title().to_ascii_lowercase(),
            self.info.pid,
        )
    }

    pub fn matches_query(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        if self.info.pid.to_string().contains(query_lower) {
            return true;
        }
        if format!("{:x}", self.info.pid).contains(query_lower) {
            return true;
        }
        if self.info.name.to_ascii_lowercase().contains(query_lower) {
            return true;
        }
        if let Some(ref dn) = self.display_name {
            if dn.to_ascii_lowercase().contains(query_lower) {
                return true;
            }
        }
        if self.info.cmdline.to_ascii_lowercase().contains(query_lower) {
            return true;
        }
        if let Some(ref sid) = self.info.steam_app_id {
            if sid.contains(query_lower) {
                return true;
            }
        }
        false
    }
}

#[derive(Debug, Default)]
pub struct ProcessPickerAction {
    pub toggle_picker_clicked: bool,
    pub refresh_requested: bool,
    pub first_or_new_scan_clicked: bool,
    pub next_scan_clicked: bool,
    pub open_maps_clicked: bool,
    pub open_settings_clicked: bool,
}

#[derive(Debug, Default)]
pub struct ProcessModalAction {
    pub selected_pid: Option<u32>,
    pub refresh_requested: bool,
    pub close_requested: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn show_header_and_process_picker(
    ui: &mut Ui,
    ctx: &egui::Context,
    lang: Language,
    selected_entry: Option<&ProcessListEntry>,
    selected_pid: Option<u32>,
    current_label: &str,
    icon_cache: &mut ProcessIconCache,
    has_active_scan: bool,
    is_scanning: bool,
    show_scan_buttons: bool,
    ptrace_warning: Option<&str>,
    is_maximized: &mut bool,
) -> ProcessPickerAction {
    let mut action = ProcessPickerAction::default();

    // Riga Titolo Trascinabile + Controlli Finestra (– □ ×) centrati perfettamente sulla stessa linea
    let header_w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(header_w, 28.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let title_resp = ui
                .horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("OxideScan")
                            .font(FontId::new(22.0, FontFamily::Proportional))
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);

                    egui::Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(0x3D, 0x2A, 0x10, 180))
                        .stroke(Stroke::new(1.0_f32, theme::ACCENT_AMBER))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Rust-based")
                                    .font(FontId::new(11.5, FontFamily::Proportional))
                                    .color(theme::ACCENT_AMBER),
                            );
                        });

                    if selected_pid.is_some() {
                        ui.add_space(6.0);
                        ui.scope(|ui| {
                            ui.spacing_mut().button_padding = Vec2::new(8.0, 2.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lang.maps_btn_label())
                                            .size(11.5)
                                            .color(theme::ACCENT_CYAN),
                                    )
                                    .fill(theme::BG_INPUT)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                                    .rounding(Rounding::same(5.0))
                                    .min_size(Vec2::new(0.0, 21.0)),
                                )
                                .on_hover_text("/proc/[pid]/maps")
                                .clicked()
                            {
                                action.open_maps_clicked = true;
                            }
                        });
                    }

                    if let Some(warn) = ptrace_warning {
                        ui.add_space(6.0);
                        ui.scope(|ui| {
                            ui.spacing_mut().button_padding = Vec2::new(8.0, 2.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lang.limited_permissions_badge())
                                            .size(11.5)
                                            .color(theme::ACCENT_AMBER),
                                    )
                                    .fill(Color32::from_rgba_unmultiplied(0x3D, 0x2A, 0x10, 140))
                                    .stroke(Stroke::new(1.0_f32, theme::ACCENT_AMBER))
                                    .rounding(Rounding::same(5.0))
                                    .min_size(Vec2::new(0.0, 21.0)),
                                )
                                .on_hover_text(warn)
                                .clicked()
                            {
                                action.open_settings_clicked = true;
                            }
                        });
                    }
                })
                .response;

            let drag_width = (ui.available_width() - 78.0).max(20.0);
            let (_, drag_resp) =
                ui.allocate_exact_size(Vec2::new(drag_width, 26.0), Sense::click_and_drag());
            if drag_resp.drag_started() || title_resp.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if drag_resp.double_clicked() {
                *is_maximized = !*is_maximized;
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(*is_maximized));
            }

            // Pulsanti finestra: da sinistra a destra [ – (Ambra) | □ (Verde) | × (Rosso) ]
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(2.0);
                theme::macos_window_controls_rtl(ui, ctx, lang, is_maximized);
            });
        },
    );

    ui.add_space(6.0);

    // Riga Selettore Processo (apre modale dedicata in stile Cheat Engine) + Refresh + Scan buttons
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;

        let btn_w = 106.0;
        let refresh_w = 32.0;
        let right_controls_w = if show_scan_buttons {
            btn_w * 2.0 + refresh_w + 18.0
        } else {
            refresh_w + 6.0
        };
        let selector_w = (ui.available_width() - right_controls_w).max(180.0);

        let (rect, resp) = ui.allocate_exact_size(Vec2::new(selector_w, 32.0), Sense::click());
        if resp.clicked() {
            action.toggle_picker_clicked = true;
        }

        if ui.is_rect_visible(rect) {
            let hovered = resp.hovered();
            let bg = if hovered {
                theme::BG_ROW_HOVER
            } else {
                theme::BG_INPUT
            };
            let border = if hovered {
                theme::ACCENT_CYAN
            } else if selected_pid.is_some() {
                theme::ACCENT_EMERALD
            } else {
                theme::BORDER_SUBTLE
            };

            let painter = ui.painter();
            painter.rect(rect, Rounding::same(7.0), bg, Stroke::new(1.2_f32, border));

            // Disegna icona reale del processo selezionato (o lente se nessuno selezionato)
            let icon_rect = Rect::from_center_size(
                Pos2::new(rect.left() + 18.0, rect.center().y),
                Vec2::splat(20.0),
            );
            let mut drew_texture = false;
            if let Some(entry) = selected_entry {
                if let Some(ref src) = entry.icon {
                    if let Some(tex) = icon_cache.get_or_load(ctx, src) {
                        Image::new(tex)
                            .fit_to_exact_size(Vec2::splat(20.0))
                            .rounding(Rounding::same(4.0))
                            .paint_at(ui, icon_rect);
                        drew_texture = true;
                    }
                }
                if !drew_texture {
                    paint_fallback_process_icon_at(painter, icon_rect, entry.fallback_kind());
                }
            } else {
                let sc = Pos2::new(icon_rect.center().x - 1.2, icon_rect.center().y - 1.2);
                let s_stroke = Stroke::new(1.4_f32, theme::TEXT_MUTED);
                painter.circle_stroke(sc, 4.2, s_stroke);
                painter.line_segment(
                    [
                        Pos2::new(sc.x + 3.0, sc.y + 3.0),
                        Pos2::new(sc.x + 6.2, sc.y + 6.2),
                    ],
                    s_stroke,
                );
            }

            // Etichetta troncata in modo sicuro dentro lo spazio disponibile
            let text_col = if selected_pid.is_some() {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_MUTED
            };
            let text_clip = Rect::from_min_max(
                Pos2::new(rect.left() + 34.0, rect.top() + 2.0),
                Pos2::new(rect.right() - 26.0, rect.bottom() - 2.0),
            );
            ui.painter().with_clip_rect(text_clip).text(
                Pos2::new(text_clip.left(), rect.center().y),
                Align2::LEFT_CENTER,
                current_label,
                FontId::new(13.5, FontFamily::Proportional),
                text_col,
            );

            // Freccia vettoriale ▼ a destra
            let cx = rect.right() - 14.0;
            let cy = rect.center().y;
            let chev_col = if hovered {
                theme::ACCENT_CYAN
            } else {
                theme::TEXT_MUTED
            };
            let chev_stroke = Stroke::new(1.5_f32, chev_col);
            painter.line_segment(
                [Pos2::new(cx - 4.0, cy - 2.0), Pos2::new(cx, cy + 2.5)],
                chev_stroke,
            );
            painter.line_segment(
                [Pos2::new(cx, cy + 2.5), Pos2::new(cx + 4.0, cy - 2.0)],
                chev_stroke,
            );
        }

        // Pulsante Refresh vettoriale 32x32 perfettamente centrato
        if theme::refresh_icon_button(
            ui,
            Vec2::new(refresh_w, 32.0),
            lang.refresh_processes_tooltip(),
        )
        .clicked()
        {
            action.refresh_requested = true;
        }

        if show_scan_buttons {
            let first_label = if has_active_scan {
                lang.new_scan()
            } else {
                lang.first_scan()
            };

            let can_first = !is_scanning && selected_pid.is_some();
            let new_scan_fill = Color32::from_rgb(0x12, 0xBA, 0x82);
            if theme::glow_action_button(
                ui,
                first_label,
                new_scan_fill,
                theme::ACCENT_CYAN,
                theme::TEXT_DARK,
                Vec2::new(btn_w, 32.0),
                can_first,
            )
            .clicked()
            {
                action.first_or_new_scan_clicked = true;
            }

            let can_next = !is_scanning && selected_pid.is_some() && has_active_scan;
            let next_scan_fill = Color32::from_rgb(0xC9, 0x8B, 0x2E);
            if theme::glow_action_button(
                ui,
                lang.next_scan(),
                next_scan_fill,
                theme::ACCENT_AMBER,
                theme::TEXT_DARK,
                Vec2::new(btn_w, 32.0),
                can_next,
            )
            .clicked()
            {
                action.next_scan_clicked = true;
            }
        }
    });

    action
}

/// Finestra modale centrata in stile Cheat Engine con icone reali, tab Applicazioni & Giochi / Tutti i Processi,
/// barra di ricerca sempre stabile (non si chiude mai al clic!) e dimensioni sempre contenute nella finestra.
#[allow(clippy::too_many_arguments)]
pub fn show_process_picker_modal(
    ctx: &egui::Context,
    lang: Language,
    entries: &[ProcessListEntry],
    icon_cache: &mut ProcessIconCache,
    search_filter: &mut String,
    active_tab: &mut ProcessPickerTab,
    highlighted_pid: &mut Option<u32>,
    just_opened: &mut bool,
) -> ProcessModalAction {
    let mut action = ProcessModalAction::default();

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        action.close_requested = true;
        return action;
    }

    let screen = ctx.screen_rect();
    let fade_t = ctx.animate_value_with_time(
        egui::Id::new("process_picker_fade_anim"),
        if *just_opened { 0.35 } else { 1.0 },
        0.16,
    );
    // Sfondo oscurato semi-trasparente animato dietro la modale (clic esterno chiude la modale)
    egui::Area::new(egui::Id::new("process_picker_backdrop"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                Rounding::same(16.0),
                Color32::from_rgba_unmultiplied(0x03, 0x0B, 0x0B, (165.0 * fade_t).round() as u8),
            );
            if resp.clicked() {
                action.close_requested = true;
            }
        });

    let modal_w = (screen.width() - 80.0).clamp(440.0, 640.0);
    let modal_h = (screen.height() - 96.0).clamp(340.0, 490.0);
    let slide_y = (1.0 - fade_t) * 14.0;

    egui::Window::new("process_picker_modal_window")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, slide_y))
        .fixed_size(Vec2::new(modal_w, modal_h))
        .frame(
            egui::Frame::none()
                .fill(theme::BG_PRIMARY)
                .stroke(Stroke::new(1.4_f32, theme::BORDER_WINDOW))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::symmetric(16.0, 14.0)),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

            // 1. Intestazione Modale
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(lang.process_picker_title())
                        .font(FontId::new(16.5, FontFamily::Proportional))
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::delete_row_icon_button(ui, lang.close_btn()).clicked() {
                        action.close_requested = true;
                    }
                    ui.add_space(4.0);
                    if theme::refresh_icon_button(
                        ui,
                        Vec2::new(24.0, 24.0),
                        lang.refresh_processes_tooltip(),
                    )
                    .clicked()
                    {
                        action.refresh_requested = true;
                    }
                });
            });

            // 2. Barra di ricerca stabile (auto-focus all'apertura, non chiude mai la finestra!)
            let search_w = ui.available_width();
            egui::Frame::none()
                .fill(theme::BG_INPUT)
                .stroke(Stroke::new(1.2_f32, theme::ACCENT_CYAN))
                .rounding(Rounding::same(7.0))
                .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                .show(ui, |ui| {
                    ui.set_width((search_w - 22.0).max(160.0));
                    ui.horizontal(|ui| {
                        theme::paint_search_icon(ui);
                        let clear_w = if search_filter.is_empty() { 0.0 } else { 24.0 };
                        let edit_w = (ui.available_width() - clear_w - 6.0).max(100.0);
                        let resp = ui.add_sized(
                            Vec2::new(edit_w, 20.0),
                            egui::TextEdit::singleline(search_filter)
                                .frame(false)
                                .font(FontId::new(13.5, FontFamily::Proportional))
                                .hint_text(lang.filter_processes_hint()),
                        );
                        if *just_opened {
                            resp.request_focus();
                            *just_opened = false;
                        }
                        if !search_filter.is_empty()
                            && theme::delete_row_icon_button(ui, lang.clear_tooltip()).clicked()
                        {
                            search_filter.clear();
                            resp.request_focus();
                        }
                    });
                });

            // 3. Schede in stile Cheat Engine: Applicazioni & Giochi | Tutti i Processi
            let q = search_filter.trim().to_ascii_lowercase();
            let apps_count = entries
                .iter()
                .filter(|e| e.is_in_apps_tab() && e.matches_query(&q))
                .count();
            let all_count = entries.iter().filter(|e| e.matches_query(&q)).count();

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (tab, label, count) in [
                    (
                        ProcessPickerTab::AppsAndGames,
                        lang.tab_apps_and_games(),
                        apps_count,
                    ),
                    (
                        ProcessPickerTab::AllProcesses,
                        lang.tab_all_processes(),
                        all_count,
                    ),
                ] {
                    let selected = *active_tab == tab;
                    let fill = if selected {
                        theme::BG_ROW_SELECTED
                    } else {
                        theme::BG_PANEL
                    };
                    let border = if selected {
                        theme::ACCENT_CYAN
                    } else {
                        theme::BORDER_SUBTLE
                    };
                    let fg = if selected {
                        theme::TEXT_PRIMARY
                    } else {
                        theme::TEXT_MUTED
                    };
                    let btn_text = format!("{} ({})", label, count);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(btn_text).size(12.5).strong().color(fg),
                            )
                            .fill(fill)
                            .stroke(Stroke::new(1.0_f32, border))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(150.0, 28.0)),
                        )
                        .clicked()
                    {
                        *active_tab = tab;
                    }
                }
            });

            // 4. Lista processi virtualizzata con icone reali 24x24
            let filtered: Vec<&ProcessListEntry> = entries
                .iter()
                .filter(|e| {
                    (*active_tab == ProcessPickerTab::AllProcesses || e.is_in_apps_tab())
                        && e.matches_query(&q)
                })
                .collect();

            // Se l'utente preme Invio, seleziona il processo evidenziato (o il primo visibile)
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                if let Some(pid) = *highlighted_pid {
                    if filtered.iter().any(|e| e.info.pid == pid) {
                        action.selected_pid = Some(pid);
                    }
                } else if let Some(first) = filtered.first() {
                    action.selected_pid = Some(first.info.pid);
                }
            }

            let list_h = (ui.available_height() - 46.0).max(140.0);
            egui::Frame::none()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .rounding(Rounding::same(8.0))
                .inner_margin(egui::Margin::symmetric(6.0, 6.0))
                .show(ui, |ui| {
                    ui.set_min_height(list_h);
                    ui.set_max_height(list_h);
                    ui.set_width(ui.available_width());

                    if filtered.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space((list_h * 0.35).max(16.0));
                            ui.label(
                                RichText::new(lang.no_matching_processes())
                                    .size(13.0)
                                    .color(theme::TEXT_MUTED),
                            );
                            if *active_tab == ProcessPickerTab::AppsAndGames && all_count > 0 {
                                ui.add_space(10.0);
                                let switch_txt =
                                    format!("{} ({})", lang.tab_all_processes(), all_count);
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(switch_txt)
                                                .size(12.5)
                                                .color(theme::ACCENT_CYAN),
                                        )
                                        .fill(theme::BG_INPUT)
                                        .stroke(Stroke::new(1.0_f32, theme::ACCENT_CYAN))
                                        .rounding(Rounding::same(6.0)),
                                    )
                                    .clicked()
                                {
                                    *active_tab = ProcessPickerTab::AllProcesses;
                                }
                            }
                        });
                        return;
                    }

                    let row_h = 36.0;
                    egui::ScrollArea::vertical()
                        .id_salt("process_picker_scroll")
                        .auto_shrink([false, false])
                        .max_height(list_h - 4.0)
                        .show_rows(ui, row_h, filtered.len(), |ui, row_range| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            let row_w = (ui.available_width() - 4.0).max(200.0);

                            for idx in row_range {
                                let entry = filtered[idx];
                                let is_sel = *highlighted_pid == Some(entry.info.pid);
                                let (row_rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(row_w, row_h - 3.0),
                                    Sense::click(),
                                );

                                if resp.clicked() {
                                    *highlighted_pid = Some(entry.info.pid);
                                }
                                if resp.double_clicked() {
                                    *highlighted_pid = Some(entry.info.pid);
                                    action.selected_pid = Some(entry.info.pid);
                                }

                                if ui.is_rect_visible(row_rect) {
                                    let bg = if is_sel {
                                        theme::BG_ROW_SELECTED
                                    } else if resp.hovered() {
                                        theme::BG_ROW_HOVER
                                    } else if idx % 2 == 1 {
                                        Color32::from_rgba_unmultiplied(0x10, 0x26, 0x23, 140)
                                    } else {
                                        Color32::TRANSPARENT
                                    };

                                    let painter = ui.painter();
                                    if bg != Color32::TRANSPARENT {
                                        painter.rect_filled(row_rect, Rounding::same(6.0), bg);
                                    }
                                    if is_sel {
                                        painter.rect_stroke(
                                            row_rect,
                                            Rounding::same(6.0),
                                            Stroke::new(1.0_f32, theme::ACCENT_CYAN),
                                        );
                                    }

                                    // Icona processo 24x24 reale o fallback vettoriale
                                    let icon_rect = Rect::from_center_size(
                                        Pos2::new(row_rect.left() + 20.0, row_rect.center().y),
                                        Vec2::splat(24.0),
                                    );
                                    let mut drew_tex = false;
                                    if let Some(ref src) = entry.icon {
                                        if let Some(tex) = icon_cache.get_or_load(ctx, src) {
                                            Image::new(tex)
                                                .fit_to_exact_size(Vec2::splat(24.0))
                                                .rounding(Rounding::same(5.0))
                                                .paint_at(ui, icon_rect);
                                            drew_tex = true;
                                        }
                                    }
                                    if !drew_tex {
                                        paint_fallback_process_icon_at(
                                            painter,
                                            icon_rect,
                                            entry.fallback_kind(),
                                        );
                                    }

                                    // Colonna destra: PID decimale + esadecimale (stile Cheat Engine)
                                    let pid_text =
                                        format!("PID {} (0x{:X})", entry.info.pid, entry.info.pid);
                                    let pid_x = row_rect.right() - 10.0;
                                    painter.text(
                                        Pos2::new(pid_x, row_rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        &pid_text,
                                        FontId::new(11.5, FontFamily::Monospace),
                                        if is_sel {
                                            theme::TEXT_PRIMARY
                                        } else {
                                            theme::TEXT_MUTED
                                        },
                                    );

                                    // Badge RAM (es. 760 MB) + Badge GIOCO / GAME per distinguere subito il gioco reale dal launcher stub
                                    let mut right_limit = row_rect.right() - 138.0;
                                    if entry.info.rss_bytes >= 1024 * 1024 {
                                        let ram_text =
                                            format_bytes_volume(entry.info.rss_bytes as usize);
                                        let ram_w = 56.0;
                                        let ram_rect = Rect::from_center_size(
                                            Pos2::new(
                                                right_limit - ram_w * 0.5,
                                                row_rect.center().y,
                                            ),
                                            Vec2::new(ram_w, 18.0),
                                        );
                                        let is_big = entry.info.rss_bytes >= 150 * 1024 * 1024;
                                        let ram_col = if is_big {
                                            theme::ACCENT_CYAN
                                        } else {
                                            theme::TEXT_MUTED
                                        };
                                        painter.rect(
                                            ram_rect,
                                            Rounding::same(4.0),
                                            Color32::from_rgba_unmultiplied(0x0B, 0x1D, 0x1C, 210),
                                            Stroke::new(
                                                0.9_f32,
                                                if is_big {
                                                    theme::BORDER_WINDOW
                                                } else {
                                                    theme::BORDER_SUBTLE
                                                },
                                            ),
                                        );
                                        painter.text(
                                            ram_rect.center(),
                                            Align2::CENTER_CENTER,
                                            &ram_text,
                                            FontId::new(10.0, FontFamily::Monospace),
                                            ram_col,
                                        );
                                        right_limit -= ram_w + 6.0;
                                    }
                                    if entry.is_game {
                                        let badge_w = 48.0;
                                        let badge_rect = Rect::from_center_size(
                                            Pos2::new(
                                                right_limit - badge_w * 0.5,
                                                row_rect.center().y,
                                            ),
                                            Vec2::new(badge_w, 18.0),
                                        );
                                        painter.rect(
                                            badge_rect,
                                            Rounding::same(4.0),
                                            Color32::from_rgba_unmultiplied(0x3D, 0x2A, 0x10, 210),
                                            Stroke::new(1.0_f32, theme::ACCENT_AMBER),
                                        );
                                        painter.text(
                                            badge_rect.center(),
                                            Align2::CENTER_CENTER,
                                            lang.game_badge(),
                                            FontId::new(10.0, FontFamily::Proportional),
                                            theme::ACCENT_AMBER,
                                        );
                                        right_limit -= badge_w + 8.0;
                                    }

                                    // Nome app/gioco + nome eseguibile se diverso
                                    let text_left = row_rect.left() + 40.0;
                                    let text_clip = Rect::from_min_max(
                                        Pos2::new(text_left, row_rect.top()),
                                        Pos2::new(
                                            right_limit.max(text_left + 40.0),
                                            row_rect.bottom(),
                                        ),
                                    );
                                    let primary = entry.primary_title();
                                    let secondary = entry
                                        .display_name
                                        .as_deref()
                                        .filter(|dn| !dn.eq_ignore_ascii_case(&entry.info.name))
                                        .map(|_| entry.info.name.as_str());

                                    let clip_painter = painter.with_clip_rect(text_clip);
                                    if let Some(sub) = secondary {
                                        clip_painter.text(
                                            Pos2::new(text_left, row_rect.center().y - 6.5),
                                            Align2::LEFT_CENTER,
                                            primary,
                                            FontId::new(13.0, FontFamily::Proportional),
                                            theme::TEXT_PRIMARY,
                                        );
                                        clip_painter.text(
                                            Pos2::new(text_left, row_rect.center().y + 7.0),
                                            Align2::LEFT_CENTER,
                                            sub,
                                            FontId::new(11.0, FontFamily::Monospace),
                                            if is_sel {
                                                theme::TEXT_PRIMARY
                                            } else {
                                                theme::TEXT_MUTED
                                            },
                                        );
                                    } else {
                                        clip_painter.text(
                                            Pos2::new(text_left, row_rect.center().y),
                                            Align2::LEFT_CENTER,
                                            primary,
                                            FontId::new(13.0, FontFamily::Proportional),
                                            theme::TEXT_PRIMARY,
                                        );
                                    }
                                }
                            }
                        });
                });

            // 5. Footer della Modale: Pulsanti Apri Processo / Chiudi
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_open = highlighted_pid
                        .is_some_and(|pid| filtered.iter().any(|e| e.info.pid == pid));
                    let open_fill = Color32::from_rgb(0x12, 0xBA, 0x82);
                    if theme::glow_action_button(
                        ui,
                        lang.open_process_btn(),
                        open_fill,
                        theme::ACCENT_CYAN,
                        theme::TEXT_DARK,
                        Vec2::new(124.0, 28.0),
                        can_open,
                    )
                    .clicked()
                    {
                        action.selected_pid = *highlighted_pid;
                    }

                    ui.add_space(6.0);

                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.close_btn())
                                    .size(12.5)
                                    .color(theme::TEXT_PRIMARY),
                            )
                            .fill(theme::BG_PANEL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(78.0, 28.0)),
                        )
                        .clicked()
                    {
                        action.close_requested = true;
                    }
                });
            });
        });

    action
}
