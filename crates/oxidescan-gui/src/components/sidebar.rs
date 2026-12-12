use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Image, Pos2, Rect, Rounding, Sense, Stroke,
    TextureHandle, Ui, Vec2,
};

use crate::i18n::Language;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Home,
    MoneyScan,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarIcon {
    Home,
    MoneyScan,
    Settings,
}

pub fn show_sidebar(
    ui: &mut Ui,
    active_tab: &mut SidebarTab,
    lang: Language,
    logo_tex: Option<&TextureHandle>,
) {
    ui.vertical_centered(|ui| {
        ui.add_space(10.0);

        // Logo ufficiale OxideScan in alto
        if let Some(tex) = logo_tex {
            ui.add(
                Image::new(tex)
                    .fit_to_exact_size(Vec2::new(60.0, 60.0))
                    .rounding(Rounding::same(30.0)),
            );
        }

        ui.add_space(16.0);

        // Voce principale: Home
        if sidebar_nav_item(
            ui,
            SidebarIcon::Home,
            lang.home(),
            *active_tab == SidebarTab::Home,
        )
        .clicked()
        {
            *active_tab = SidebarTab::Home;
        }

        ui.add_space(4.0);

        // Voce dedicata subito sotto Home: Money Scan / Scan Soldi
        if sidebar_nav_item(
            ui,
            SidebarIcon::MoneyScan,
            lang.money_scan_nav(),
            *active_tab == SidebarTab::MoneyScan,
        )
        .on_hover_text(lang.money_scan_nav_tooltip())
        .clicked()
        {
            *active_tab = SidebarTab::MoneyScan;
        }

        // Spinge Impostazioni in fondo alla sidebar lasciando margine sicuro
        let rem = (ui.available_height() - 44.0).max(12.0);
        ui.add_space(rem);

        if sidebar_nav_item(
            ui,
            SidebarIcon::Settings,
            lang.settings(),
            *active_tab == SidebarTab::Settings,
        )
        .clicked()
        {
            *active_tab = SidebarTab::Settings;
        }
    });
}

fn sidebar_nav_item(ui: &mut Ui, icon: SidebarIcon, label: &str, selected: bool) -> egui::Response {
    let desired_size = Vec2::new(ui.available_width(), 34.0);
    let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());

    if ui.is_rect_visible(rect) {
        let sel_t = ui
            .ctx()
            .animate_bool_responsive(response.id.with("sel"), selected);
        let hov_t = ui
            .ctx()
            .animate_bool_responsive(response.id.with("hov"), response.hovered() && !selected);
        let painter = ui.painter();

        if sel_t > 0.01 {
            let bg = Color32::from_rgba_unmultiplied(0x24, 0x56, 0x4A, (195.0 * sel_t) as u8);
            painter.rect_filled(rect, Rounding::same(6.0), bg);

            // Indicatore verticale ambra che si espande fluidamente dal centro
            let bar_h = ((rect.height() - 12.0).max(8.0)) * sel_t;
            let bar_rect = Rect::from_center_size(
                Pos2::new(rect.left() + 3.5, rect.center().y),
                Vec2::new(3.0, bar_h),
            );
            painter.rect_filled(bar_rect, Rounding::same(1.5), theme::ACCENT_AMBER);
        }
        if hov_t > 0.01 {
            let bg = Color32::from_rgba_unmultiplied(0x18, 0x3D, 0x35, (125.0 * hov_t) as u8);
            painter.rect_filled(rect, Rounding::same(6.0), bg);
        }

        let icon_color = theme::lerp_color(theme::TEXT_MUTED, theme::ACCENT_AMBER, sel_t);
        let text_color = theme::lerp_color(
            theme::TEXT_MUTED,
            theme::TEXT_PRIMARY,
            sel_t.max(hov_t * 0.65),
        );

        let ic = Pos2::new(rect.left() + 14.5, rect.center().y);
        let stroke = Stroke::new(1.5_f32, icon_color);

        match icon {
            SidebarIcon::Home => {
                let roof_top = Pos2::new(ic.x, ic.y - 5.2);
                let roof_l = Pos2::new(ic.x - 5.8, ic.y - 0.2);
                let roof_r = Pos2::new(ic.x + 5.8, ic.y - 0.2);
                painter.line_segment([roof_l, roof_top], stroke);
                painter.line_segment([roof_top, roof_r], stroke);

                let wall_tl = Pos2::new(ic.x - 3.8, ic.y - 0.8);
                let wall_bl = Pos2::new(ic.x - 3.8, ic.y + 4.8);
                let wall_br = Pos2::new(ic.x + 3.8, ic.y + 4.8);
                let wall_tr = Pos2::new(ic.x + 3.8, ic.y - 0.8);
                painter.line_segment([wall_tl, wall_bl], stroke);
                painter.line_segment([wall_bl, wall_br], stroke);
                painter.line_segment([wall_br, wall_tr], stroke);
            }
            SidebarIcon::MoneyScan => {
                // Moneta/radar vettoriale: cerchio esterno + simbolo "$" geometrico pulito
                painter.circle_stroke(ic, 5.8, stroke);
                let thin = Stroke::new(1.3_f32, icon_color);
                painter.line_segment(
                    [Pos2::new(ic.x, ic.y - 4.0), Pos2::new(ic.x, ic.y + 4.0)],
                    thin,
                );
                painter.line_segment(
                    [
                        Pos2::new(ic.x + 2.2, ic.y - 2.2),
                        Pos2::new(ic.x - 1.4, ic.y - 2.2),
                    ],
                    thin,
                );
                painter.line_segment(
                    [
                        Pos2::new(ic.x - 1.4, ic.y - 2.2),
                        Pos2::new(ic.x - 1.4, ic.y),
                    ],
                    thin,
                );
                painter.line_segment(
                    [Pos2::new(ic.x - 1.4, ic.y), Pos2::new(ic.x + 1.6, ic.y)],
                    thin,
                );
                painter.line_segment(
                    [
                        Pos2::new(ic.x + 1.6, ic.y),
                        Pos2::new(ic.x + 1.6, ic.y + 2.2),
                    ],
                    thin,
                );
                painter.line_segment(
                    [
                        Pos2::new(ic.x + 1.6, ic.y + 2.2),
                        Pos2::new(ic.x - 2.2, ic.y + 2.2),
                    ],
                    thin,
                );
            }
            SidebarIcon::Settings => {
                painter.circle_stroke(ic, 2.5, stroke);
                let teeth = 8;
                for i in 0..teeth {
                    let angle = (i as f32) * std::f32::consts::TAU / (teeth as f32);
                    let p_in = Pos2::new(ic.x + 3.4 * angle.cos(), ic.y + 3.4 * angle.sin());
                    let p_out = Pos2::new(ic.x + 5.4 * angle.cos(), ic.y + 5.4 * angle.sin());
                    painter.line_segment([p_in, p_out], stroke);
                }
            }
        }

        painter.text(
            Pos2::new(rect.left() + 25.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::new(11.8, FontFamily::Proportional),
            text_color,
        );
    }

    response
}
