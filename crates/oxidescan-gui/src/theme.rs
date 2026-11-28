use eframe::egui::{
    self, epaint::Mesh, Align2, Color32, ColorImage, CursorIcon, FontFamily, FontId, Pos2, Rect,
    ResizeDirection, Response, Rounding, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui,
    Vec2, ViewportCommand,
};

use crate::i18n::Language;

// Palette principale OxideScan
pub const BG_PRIMARY: Color32 = Color32::from_rgb(0x0C, 0x1A, 0x1A);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(0x0E, 0x26, 0x21);
pub const BG_PANEL: Color32 = Color32::from_rgb(0x0E, 0x21, 0x1F);
pub const BG_INPUT: Color32 = Color32::from_rgb(0x08, 0x15, 0x14);
pub const BG_ROW_SELECTED: Color32 = Color32::from_rgb(0x16, 0x7A, 0x62);
pub const BG_ROW_HOVER: Color32 = Color32::from_rgb(0x14, 0x2E, 0x2A);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x1F, 0x45, 0x3E);
pub const BORDER_WINDOW: Color32 = Color32::from_rgb(0x2B, 0x5E, 0x52);

pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0x00, 0xFF, 0xD0);
pub const ACCENT_EMERALD: Color32 = Color32::from_rgb(0x14, 0xE8, 0x9E);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(0xFF, 0xAA, 0x33);
pub const ACCENT_RED: Color32 = Color32::from_rgb(0xFF, 0x4D, 0x4D);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xE8, 0xF7, 0xF4);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x82, 0xAA, 0xA2);
pub const TEXT_DARK: Color32 = Color32::from_rgb(0x06, 0x18, 0x14);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrafficLightKind {
    Minimize,
    Maximize,
    Close,
}

pub fn apply_oxide_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = BG_PANEL;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = Color32::from_rgb(0x10, 0x25, 0x23);
    visuals.override_text_color = Some(TEXT_PRIMARY);

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);

    visuals.widgets.inactive.bg_fill = BG_INPUT;
    visuals.widgets.inactive.weak_bg_fill = BG_INPUT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);

    visuals.widgets.hovered.bg_fill = BG_ROW_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_ROW_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, ACCENT_CYAN);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, ACCENT_CYAN);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);

    visuals.widgets.active.bg_fill = BG_ROW_SELECTED;
    visuals.widgets.active.weak_bg_fill = BG_ROW_SELECTED;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, ACCENT_CYAN);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(6.0);

    visuals.selection.bg_fill = BG_ROW_SELECTED;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_CYAN);

    style.visuals = visuals;
    ctx.set_style(style);
}

/// Carica il logo ufficiale PNG come texture `egui`.
pub fn load_logo_texture(ctx: &egui::Context, png_bytes: &[u8]) -> Option<TextureHandle> {
    let img = image::load_from_memory(png_bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(
        "oxidescan_official_logo",
        color_image,
        TextureOptions::LINEAR,
    ))
}

/// Gestisce il ridimensionamento nativo dai bordi e dagli angoli per la finestra borderless (`with_decorations(false)`).
pub fn handle_frameless_window_resize(ctx: &egui::Context, window_rect: Rect, is_maximized: bool) {
    if is_maximized {
        return;
    }

    let edge = 7.0;
    let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
    let Some(pos) = pointer_pos else {
        return;
    };

    let near_left = pos.x <= window_rect.left() + edge;
    let near_right = pos.x >= window_rect.right() - edge;
    let near_top = pos.y <= window_rect.top() + edge;
    let near_bottom = pos.y >= window_rect.bottom() - edge;

    let direction = match (near_left, near_right, near_top, near_bottom) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
        (true, _, _, _) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
        (_, true, _, _) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
        _ => None,
    };

    if let Some((dir, cursor)) = direction {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}

/// Controlli finestra circolari per layout Right-To-Left (in alto a destra).
/// Ordine visivo da sinistra a destra:
///   [ – (Minimizza, Ambra) ]  [ □ (Massimizza, Verde) ]  [ × (Chiudi, Rosso all'angolo destro) ]
pub fn macos_window_controls_rtl(
    ui: &mut Ui,
    ctx: &egui::Context,
    lang: Language,
    is_maximized: &mut bool,
) {
    ui.spacing_mut().item_spacing.x = 7.0;

    // 1° inserito in RTL -> più a destra: Chiudi (Rosso ×)
    let close_resp = traffic_light_button(
        ui,
        Color32::from_rgb(0xFF, 0x5F, 0x56),
        TrafficLightKind::Close,
        lang.window_close_tooltip(),
    );
    if close_resp.clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    // 2° inserito in RTL -> al centro: Massimizza / Ripristina (Verde □)
    let max_resp = traffic_light_button(
        ui,
        Color32::from_rgb(0x27, 0xC9, 0x3F),
        TrafficLightKind::Maximize,
        lang.window_maximize_tooltip(*is_maximized),
    );
    if max_resp.clicked() {
        *is_maximized = !*is_maximized;
        ctx.send_viewport_cmd(ViewportCommand::Maximized(*is_maximized));
    }

    // 3° inserito in RTL -> a sinistra: Minimizza (Ambra –)
    let min_resp = traffic_light_button(
        ui,
        Color32::from_rgb(0xFF, 0xBD, 0x2E),
        TrafficLightKind::Minimize,
        lang.window_minimize_tooltip(),
    );
    if min_resp.clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
}

fn traffic_light_button(
    ui: &mut Ui,
    base_color: Color32,
    kind: TrafficLightKind,
    tooltip: &str,
) -> Response {
    let size = Vec2::splat(14.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_text(tooltip);

    if ui.is_rect_visible(rect) {
        let hover_t = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
        let center = rect.center();
        let radius = 6.5;

        let fill = lerp_color(base_color, Color32::WHITE, 0.14 * hover_t);

        let painter = ui.painter();
        painter.circle(
            center,
            radius,
            fill,
            Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 95)),
        );

        // Disegno vettoriale geometricamente centrato con dissolvenza fluida all'hover
        if hover_t > 0.05 {
            let alpha = (hover_t * 255.0).round() as u8;
            let icon_stroke = Stroke::new(
                1.65_f32,
                Color32::from_rgba_unmultiplied(0x12, 0x1A, 0x1A, alpha),
            );
            match kind {
                TrafficLightKind::Minimize => {
                    painter.line_segment(
                        [
                            Pos2::new(center.x - 3.3, center.y),
                            Pos2::new(center.x + 3.3, center.y),
                        ],
                        icon_stroke,
                    );
                }
                TrafficLightKind::Maximize => {
                    let sq = Rect::from_center_size(center, Vec2::splat(5.8));
                    painter.rect_stroke(sq, Rounding::same(1.0), icon_stroke);
                }
                TrafficLightKind::Close => {
                    let d = 2.8;
                    painter.line_segment(
                        [
                            Pos2::new(center.x - d, center.y - d),
                            Pos2::new(center.x + d, center.y + d),
                        ],
                        icon_stroke,
                    );
                    painter.line_segment(
                        [
                            Pos2::new(center.x - d, center.y + d),
                            Pos2::new(center.x + d, center.y - d),
                        ],
                        icon_stroke,
                    );
                }
            }
        }
    }

    resp
}

/// Pulsante icona Refresh vettoriale perfettamente centrato.
pub fn refresh_icon_button(ui: &mut Ui, desired_size: Vec2, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(desired_size, Sense::click());
    let resp = resp.on_hover_text(tooltip);

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let active = resp.is_pointer_button_down_on();

        let bg = if active {
            BG_ROW_SELECTED
        } else if hovered {
            BG_ROW_HOVER
        } else {
            BG_INPUT
        };
        let border = if hovered || active {
            ACCENT_CYAN
        } else {
            BORDER_SUBTLE
        };
        let fg = if hovered || active {
            ACCENT_CYAN
        } else {
            TEXT_PRIMARY
        };

        let painter = ui.painter();
        painter.rect(rect, Rounding::same(6.0), bg, Stroke::new(1.1_f32, border));

        let c = rect.center();
        let r = (desired_size.min_elem() * 0.23).clamp(4.8, 6.8);
        let stroke = Stroke::new(1.6_f32, fg);

        let steps = 18;
        let start_angle = -std::f32::consts::FRAC_PI_4;
        let sweep = std::f32::consts::PI * 1.45;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let a = start_angle + sweep * (i as f32 / steps as f32);
            pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
        }
        for seg in pts.windows(2) {
            painter.line_segment([seg[0], seg[1]], stroke);
        }

        if let Some(&tip) = pts.last() {
            let end_angle = start_angle + sweep;
            let tx = -end_angle.sin();
            let ty = end_angle.cos();
            let nx = -end_angle.cos();
            let ny = -end_angle.sin();
            let wing = 3.2;
            let p1 = Pos2::new(
                tip.x - tx * wing + nx * (wing * 0.65),
                tip.y - ty * wing + ny * (wing * 0.65),
            );
            let p2 = Pos2::new(
                tip.x - tx * wing - nx * (wing * 0.65),
                tip.y - ty * wing - ny * (wing * 0.65),
            );
            painter.line_segment([tip, p1], stroke);
            painter.line_segment([tip, p2], stroke);
        }
    }

    resp
}

/// Pulsante icona `+` vettoriale per aggiungere un indirizzo manuale.
pub fn plus_icon_button(ui: &mut Ui, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(22.0, 20.0), Sense::click());
    let resp = resp.on_hover_text(tooltip);

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let fg = if hovered { ACCENT_CYAN } else { TEXT_PRIMARY };
        let bg = if hovered {
            BG_ROW_HOVER
        } else {
            Color32::from_rgba_unmultiplied(0x14, 0x2E, 0x2A, 140)
        };
        let border = if hovered { ACCENT_CYAN } else { BORDER_SUBTLE };

        let painter = ui.painter();
        painter.rect(rect, Rounding::same(5.0), bg, Stroke::new(1.0_f32, border));

        let c = rect.center();
        let d = 4.2;
        let stroke = Stroke::new(1.6_f32, fg);
        painter.line_segment([Pos2::new(c.x - d, c.y), Pos2::new(c.x + d, c.y)], stroke);
        painter.line_segment([Pos2::new(c.x, c.y - d), Pos2::new(c.x, c.y + d)], stroke);
    }

    resp
}

/// Pulsante icona cestino vettoriale per svuotare la Cheat List.
pub fn trash_icon_button(ui: &mut Ui, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(22.0, 20.0), Sense::click());
    let resp = resp.on_hover_text(tooltip);

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let fg = if hovered { ACCENT_RED } else { TEXT_MUTED };
        let bg = if hovered {
            Color32::from_rgba_unmultiplied(0xFF, 0x4D, 0x4D, 30)
        } else {
            Color32::from_rgba_unmultiplied(0x14, 0x2E, 0x2A, 140)
        };
        let border = if hovered { ACCENT_RED } else { BORDER_SUBTLE };

        let painter = ui.painter();
        painter.rect(rect, Rounding::same(5.0), bg, Stroke::new(1.0_f32, border));

        let c = rect.center();
        let stroke = Stroke::new(1.3_f32, fg);
        // Coperchio + manico
        painter.line_segment(
            [
                Pos2::new(c.x - 4.5, c.y - 3.2),
                Pos2::new(c.x + 4.5, c.y - 3.2),
            ],
            stroke,
        );
        painter.line_segment(
            [
                Pos2::new(c.x - 1.8, c.y - 4.8),
                Pos2::new(c.x + 1.8, c.y - 4.8),
            ],
            stroke,
        );
        // Corpo del cestino
        let body = Rect::from_min_max(
            Pos2::new(c.x - 3.6, c.y - 3.0),
            Pos2::new(c.x + 3.6, c.y + 4.8),
        );
        painter.rect_stroke(body, Rounding::same(1.0), stroke);
        // Lineette interne
        painter.line_segment(
            [
                Pos2::new(c.x - 1.3, c.y - 1.2),
                Pos2::new(c.x - 1.3, c.y + 3.2),
            ],
            Stroke::new(1.0_f32, fg),
        );
        painter.line_segment(
            [
                Pos2::new(c.x + 1.3, c.y - 1.2),
                Pos2::new(c.x + 1.3, c.y + 3.2),
            ],
            Stroke::new(1.0_f32, fg),
        );
    }

    resp
}

/// Pulsante icona `×` compatto per eliminare una singola riga della Cheat List.
pub fn delete_row_icon_button(ui: &mut Ui, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    let resp = resp.on_hover_text(tooltip);

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let fg = if hovered { ACCENT_RED } else { TEXT_MUTED };
        let painter = ui.painter();
        if hovered {
            painter.rect_filled(
                rect,
                Rounding::same(4.0),
                Color32::from_rgba_unmultiplied(0xFF, 0x4D, 0x4D, 35),
            );
        }
        let c = rect.center();
        let d = 3.5;
        let stroke = Stroke::new(1.5_f32, fg);
        painter.line_segment(
            [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(c.x - d, c.y + d), Pos2::new(c.x + d, c.y - d)],
            stroke,
        );
    }

    resp
}

/// Disegna una lente d'ingrandimento vettoriale compatta dentro i campi di ricerca.
pub fn paint_search_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let c = Pos2::new(rect.center().x - 1.2, rect.center().y - 1.2);
        let stroke = Stroke::new(1.4_f32, TEXT_MUTED);
        let painter = ui.painter();
        painter.circle_stroke(c, 4.0, stroke);
        painter.line_segment(
            [
                Pos2::new(c.x + 2.8, c.y + 2.8),
                Pos2::new(c.x + 6.0, c.y + 6.0),
            ],
            stroke,
        );
    }
}

/// Disegna frecce vettoriali ↑ / ↓ per la colonna trend nella tabella risultati.
pub fn paint_trend_arrows(ui: &mut Ui, up_color: Color32, down_color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 16.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let cy = rect.center().y;

    // Freccia Su (sinistra)
    let ux = rect.left() + 6.0;
    let u_stroke = Stroke::new(1.6_f32, up_color);
    painter.line_segment([Pos2::new(ux, cy + 4.5), Pos2::new(ux, cy - 4.5)], u_stroke);
    painter.line_segment(
        [Pos2::new(ux - 3.0, cy - 1.5), Pos2::new(ux, cy - 4.5)],
        u_stroke,
    );
    painter.line_segment(
        [Pos2::new(ux + 3.0, cy - 1.5), Pos2::new(ux, cy - 4.5)],
        u_stroke,
    );

    // Freccia Giù (destra)
    let dx = rect.left() + 19.0;
    let d_stroke = Stroke::new(1.6_f32, down_color);
    painter.line_segment([Pos2::new(dx, cy - 4.5), Pos2::new(dx, cy + 4.5)], d_stroke);
    painter.line_segment(
        [Pos2::new(dx - 3.0, cy + 1.5), Pos2::new(dx, cy + 4.5)],
        d_stroke,
    );
    painter.line_segment(
        [Pos2::new(dx + 3.0, cy + 1.5), Pos2::new(dx, cy + 4.5)],
        d_stroke,
    );
}

/// Pulsante compatto vettoriale per espandere/ripristinare una sezione.
pub fn section_expand_button(ui: &mut Ui, is_expanded: bool, tooltip: &str) -> Response {
    let desired = Vec2::new(22.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let resp = resp.on_hover_text(tooltip);

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let active_col = if is_expanded || hovered {
            ACCENT_CYAN
        } else {
            TEXT_MUTED
        };
        let border_col = if is_expanded || hovered {
            ACCENT_CYAN
        } else {
            BORDER_SUBTLE
        };
        let bg = if is_expanded {
            Color32::from_rgba_unmultiplied(0x16, 0x7A, 0x62, 130)
        } else if hovered {
            BG_ROW_HOVER
        } else {
            Color32::from_rgba_unmultiplied(0x14, 0x2E, 0x2A, 140)
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            Rounding::same(5.0),
            bg,
            Stroke::new(1.0_f32, border_col),
        );

        let c = rect.center();
        let stroke = Stroke::new(1.4_f32, active_col);
        let d = 3.6;

        let bl = Pos2::new(c.x - d, c.y + d);
        let tr = Pos2::new(c.x + d, c.y - d);
        painter.line_segment([bl, tr], stroke);

        if is_expanded {
            painter.line_segment([c, Pos2::new(c.x - 2.6, c.y)], stroke);
            painter.line_segment([c, Pos2::new(c.x, c.y + 2.6)], stroke);
            painter.line_segment([c, Pos2::new(c.x + 2.6, c.y)], stroke);
            painter.line_segment([c, Pos2::new(c.x, c.y - 2.6)], stroke);
        } else {
            painter.line_segment([tr, Pos2::new(tr.x - 3.0, tr.y)], stroke);
            painter.line_segment([tr, Pos2::new(tr.x, tr.y + 3.0)], stroke);
            painter.line_segment([bl, Pos2::new(bl.x + 3.0, bl.y)], stroke);
            painter.line_segment([bl, Pos2::new(bl.x, bl.y - 3.0)], stroke);
        }
    }

    resp
}

/// Badge informativo circolare `i` con tooltip esplicativo.
pub fn info_badge(ui: &mut Ui, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(17.0), Sense::hover());
    let resp = resp.on_hover_text(tooltip);

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let col = if hovered { ACCENT_CYAN } else { TEXT_MUTED };
        let bg = if hovered {
            Color32::from_rgba_unmultiplied(0x00, 0xFF, 0xD0, 35)
        } else {
            Color32::from_rgba_unmultiplied(0x14, 0x2E, 0x2A, 150)
        };
        let c = rect.center();
        let painter = ui.painter();
        painter.circle(c, 7.5, bg, Stroke::new(1.0_f32, col));
        painter.circle_filled(Pos2::new(c.x, c.y - 2.8), 1.0, col);
        painter.line_segment(
            [Pos2::new(c.x, c.y - 0.6), Pos2::new(c.x, c.y + 3.4)],
            Stroke::new(1.5_f32, col),
        );
    }

    resp
}

/// Divisore verticale trascinabile (per ridimensionare dinamicamente colonna sinistra vs destra).
pub fn vertical_splitter(ui: &mut Ui, id_salt: &str, height: f32) -> Response {
    let desired = Vec2::new(8.0, height);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    let _ = id_salt;

    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }

    if ui.is_rect_visible(rect) {
        let active = resp.hovered() || resp.dragged();
        let line_color = if active { ACCENT_CYAN } else { BORDER_SUBTLE };
        let grip_h = 32.0_f32.min(height * 0.4);
        let center = rect.center();
        let pill_rect = Rect::from_center_size(center, Vec2::new(3.0, grip_h));
        ui.painter()
            .rect_filled(pill_rect, Rounding::same(1.5), line_color);
    }

    resp
}

/// Divisore orizzontale trascinabile (per ridimensionare dinamicamente l'altezza tra due sezioni).
pub fn horizontal_splitter(ui: &mut Ui, width: f32) -> Response {
    let desired = Vec2::new(width, 8.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click_and_drag());

    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }

    if ui.is_rect_visible(rect) {
        let active = resp.hovered() || resp.dragged();
        let line_color = if active { ACCENT_CYAN } else { BORDER_SUBTLE };
        let grip_w = 40.0_f32.min(width * 0.3);
        let center = rect.center();
        let pill_rect = Rect::from_center_size(center, Vec2::new(grip_w, 3.0));
        ui.painter()
            .rect_filled(pill_rect, Rounding::same(1.5), line_color);
    }

    resp
}

/// Toggle switch a pillola arrotondata.
pub fn pill_toggle(ui: &mut Ui, on: &mut bool, active_color: Color32) -> Response {
    let desired_size = Vec2::new(36.0, 19.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());

    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let bg_off = Color32::from_rgb(0x1C, 0x30, 0x2E);
        let bg_fill = lerp_color(bg_off, active_color, how_on);
        let border_col = lerp_color(BORDER_SUBTLE, active_color, how_on);

        let radius = rect.height() * 0.5;
        ui.painter().rect(
            rect,
            Rounding::same(radius),
            bg_fill,
            Stroke::new(1.0_f32, border_col),
        );

        let knob_radius = rect.height() * 0.36;
        let left_x = rect.left() + knob_radius + 3.0;
        let right_x = rect.right() - knob_radius - 3.0;
        let knob_x = egui::lerp(left_x..=right_x, how_on);
        let knob_center = Pos2::new(knob_x, rect.center().y);

        let knob_color = if *on {
            Color32::WHITE
        } else {
            Color32::from_rgb(0x88, 0xA4, 0xA0)
        };
        ui.painter()
            .circle_filled(knob_center, knob_radius, knob_color);
    }

    response
}

/// Pulsante principale con effetto glow ("New Scan" / "First Scan" e "Next Scan").
pub fn glow_action_button(
    ui: &mut Ui,
    label: &str,
    fill_color: Color32,
    border_color: Color32,
    text_color: Color32,
    desired_size: Vec2,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired_size, sense);

    if ui.is_rect_visible(rect) {
        let hover_t = if enabled {
            ui.ctx()
                .animate_bool_responsive(response.id, response.hovered())
        } else {
            0.0
        };
        let active = enabled && response.is_pointer_button_down_on();

        let glow_alpha = if !enabled {
            8
        } else if active {
            72
        } else {
            (22.0 + hover_t * 32.0).round() as u8
        };

        let glow_rect = rect.expand(1.5 + hover_t * 1.2);
        ui.painter().rect_filled(
            glow_rect,
            Rounding::same(8.5),
            Color32::from_rgba_unmultiplied(
                border_color.r(),
                border_color.g(),
                border_color.b(),
                glow_alpha,
            ),
        );

        let bg = if !enabled {
            lerp_color(fill_color, BG_PRIMARY, 0.55)
        } else if active {
            lerp_color(fill_color, Color32::BLACK, 0.15)
        } else {
            lerp_color(fill_color, Color32::WHITE, 0.14 * hover_t)
        };

        let border = if enabled { border_color } else { BORDER_SUBTLE };
        let fg = if enabled { text_color } else { TEXT_MUTED };

        ui.painter()
            .rect(rect, Rounding::same(7.0), bg, Stroke::new(1.4_f32, border));

        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(13.5, FontFamily::Proportional),
            fg,
        );
    }

    response
}

/// Barra di progresso a capsula arrotondata con sfumatura Ciano (#00FFD0) -> Verde (#22E58A) -> Ambra (#FFAA33)
/// e leggero bagliore scorrevole (`shimmer_t`: `0.0..=1.0`, o `None` a riposo).
pub fn gradient_telemetry_bar(ui: &mut Ui, progress: f32, shimmer_t: Option<f32>, label: &str) {
    let desired_size = Vec2::new(ui.available_width(), 24.0);
    let (rect, _) = ui.allocate_exact_size(desired_size, Sense::hover());

    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter();
    let radius_val = rect.height() * 0.5;
    let radius = Rounding::same(radius_val);
    let clamped = progress.clamp(0.0, 1.0);

    // 1. Sfondo scuro della capsula
    painter.rect_filled(rect, radius, BG_INPUT);

    // 2. Riempimento gradiente con profilo esattamente arrotondato (capsula poligonale convessa)
    if clamped > 0.01 {
        let inner = rect.shrink(1.5);
        let fill_w = (inner.width() * clamped).clamp(inner.height(), inner.width());
        let fill_rect = Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
        let r = (fill_rect.height() * 0.5).min(fill_rect.width() * 0.5);

        let color_at_x = |x: f32| -> Color32 {
            let t = ((x - inner.left()) / inner.width().max(1.0)).clamp(0.0, 1.0);
            let base = if t < 0.5 {
                lerp_color(ACCENT_CYAN, ACCENT_EMERALD, t * 2.0)
            } else {
                lerp_color(ACCENT_EMERALD, ACCENT_AMBER, (t - 0.5) * 2.0)
            };
            if let Some(st) = shimmer_t {
                let dist = (t - st).abs();
                let band = (1.0 - dist / 0.14).clamp(0.0, 1.0);
                lerp_color(base, Color32::WHITE, band * band * 0.35)
            } else {
                base
            }
        };

        let segs: usize = 12;
        let mut contour: Vec<Pos2> = Vec::with_capacity((segs + 1) * 2);

        // Semicerchio destro (da -PI/2 a +PI/2)
        let rc = Pos2::new(fill_rect.right() - r, fill_rect.center().y);
        for i in 0..=segs {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / segs as f32);
            contour.push(Pos2::new(rc.x + r * a.cos(), rc.y + r * a.sin()));
        }

        // Semicerchio sinistro (da +PI/2 a +3*PI/2)
        let lc = Pos2::new(fill_rect.left() + r, fill_rect.center().y);
        for i in 0..=segs {
            let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / segs as f32);
            contour.push(Pos2::new(lc.x + r * a.cos(), lc.y + r * a.sin()));
        }

        let center = fill_rect.center();
        let mut mesh = Mesh::default();
        mesh.colored_vertex(center, color_at_x(center.x));
        for &pt in &contour {
            mesh.colored_vertex(pt, color_at_x(pt.x));
        }

        let n = contour.len() as u32;
        for i in 0..n {
            let next = (i + 1) % n;
            mesh.add_triangle(0, 1 + i, 1 + next);
        }

        painter.add(Shape::mesh(mesh));
    }

    // 3. Bordo nitido disegnato SOPRA il gradiente
    let border_col = if clamped > 0.01 {
        ACCENT_CYAN
    } else {
        BORDER_SUBTLE
    };
    painter.rect_stroke(rect, radius, Stroke::new(1.1_f32, border_col));

    let text_col = if clamped > 0.35 {
        TEXT_DARK
    } else {
        TEXT_MUTED
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(12.5, FontFamily::Proportional),
        text_col,
    );
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8;
    let al = (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}
