//! Cache GPU per le icone reali dei processi (PNG, JPG, ICO, BMP, SVG e icone Windows PE `.exe`)
//! con decodifica progressiva per mantenere sempre 60 FPS nello scorrimento della lista processi.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use eframe::egui::{
    self, Color32, ColorImage, Pos2, Rect, Rounding, Stroke, TextureHandle, TextureOptions, Vec2,
};
use image::imageops::FilterType;
use oxidescan_core::{extract_pe_icon_bytes, IconSource};
use resvg::tiny_skia;
use resvg::usvg::{self, TreeParsing};

use crate::theme;

const ICON_TARGET_PX: u32 = 32;
const MAX_DECODES_PER_FRAME: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallbackIconKind {
    Game,
    DesktopApp,
    Terminal,
    System,
}

#[derive(Default)]
pub struct ProcessIconCache {
    textures: HashMap<IconSource, Option<TextureHandle>>,
    decoded_this_frame: usize,
}

impl ProcessIconCache {
    pub fn begin_frame(&mut self) {
        self.decoded_this_frame = 0;
    }

    /// Restituisce la texture GPU dell'icona se già caricata, oppure la decodifica in modo
    /// controllato (massimo `MAX_DECODES_PER_FRAME` per frame) richiedendo un repaint fluido.
    pub fn get_or_load(
        &mut self,
        ctx: &egui::Context,
        source: &IconSource,
    ) -> Option<&TextureHandle> {
        if !self.textures.contains_key(source) {
            if self.decoded_this_frame >= MAX_DECODES_PER_FRAME {
                ctx.request_repaint();
                return None;
            }
            self.decoded_this_frame += 1;
            let loaded = decode_icon_source(source).map(|img| {
                let tex_name = format!("proc_icon_{:?}", source);
                ctx.load_texture(tex_name, img, TextureOptions::LINEAR)
            });
            self.textures.insert(source.clone(), loaded);
        }

        self.textures.get(source).and_then(|opt| opt.as_ref())
    }
}

fn decode_icon_source(source: &IconSource) -> Option<ColorImage> {
    match source {
        IconSource::ImageFile(path) => decode_image_file(path),
        IconSource::WindowsPeExe(exe_path) => {
            let bytes = extract_pe_icon_bytes(exe_path)?;
            decode_raster_bytes(&bytes)
        }
    }
}

fn decode_image_file(path: &Path) -> Option<ColorImage> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let bytes = fs::read(path).ok()?;
    if ext == "svg" || ext == "svgz" {
        decode_svg_bytes(&bytes)
    } else {
        decode_raster_bytes(&bytes)
    }
}

fn decode_raster_bytes(bytes: &[u8]) -> Option<ColorImage> {
    let dyn_img = image::load_from_memory(bytes).ok()?;
    let resized = if dyn_img.width() > ICON_TARGET_PX || dyn_img.height() > ICON_TARGET_PX {
        dyn_img.resize(ICON_TARGET_PX, ICON_TARGET_PX, FilterType::Triangle)
    } else {
        dyn_img
    };
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

fn decode_svg_bytes(bytes: &[u8]) -> Option<ColorImage> {
    let opt = usvg::Options::default();
    let utree = usvg::Tree::from_data(bytes, &opt).ok()?;
    let rtree = resvg::Tree::from_usvg(&utree);

    let mut pixmap = tiny_skia::Pixmap::new(ICON_TARGET_PX, ICON_TARGET_PX)?;
    let w = rtree.size.width().max(1.0);
    let h = rtree.size.height().max(1.0);
    let target_f = ICON_TARGET_PX as f32;
    let scale = (target_f / w).min(target_f / h);
    let dx = (target_f - w * scale) * 0.5;
    let dy = (target_f - h * scale) * 0.5;
    let ts = tiny_skia::Transform::from_translate(dx, dy).pre_scale(scale, scale);

    rtree.render(ts, &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied(
        [ICON_TARGET_PX as usize, ICON_TARGET_PX as usize],
        pixmap.data(),
    ))
}

/// Disegna un'icona vettoriale pulita per categoria direttamente in un `Rect` tramite `Painter`.
pub fn paint_fallback_process_icon_at(painter: &egui::Painter, rect: Rect, kind: FallbackIconKind) {
    let size = rect.width().min(rect.height());

    let (bg, border, fg) = match kind {
        FallbackIconKind::Game => (
            Color32::from_rgba_unmultiplied(0x3D, 0x2A, 0x10, 190),
            theme::ACCENT_AMBER,
            theme::ACCENT_AMBER,
        ),
        FallbackIconKind::DesktopApp => (
            Color32::from_rgba_unmultiplied(0x0E, 0x35, 0x30, 190),
            theme::ACCENT_CYAN,
            theme::ACCENT_CYAN,
        ),
        FallbackIconKind::Terminal => (
            Color32::from_rgba_unmultiplied(0x0E, 0x30, 0x24, 190),
            theme::ACCENT_EMERALD,
            theme::ACCENT_EMERALD,
        ),
        FallbackIconKind::System => (
            Color32::from_rgba_unmultiplied(0x16, 0x2A, 0x28, 170),
            theme::BORDER_SUBTLE,
            theme::TEXT_MUTED,
        ),
    };

    painter.rect(rect, Rounding::same(5.0), bg, Stroke::new(1.0_f32, border));

    let c = rect.center();
    let s = size / 24.0;
    let stroke = Stroke::new(1.4 * s.clamp(0.8, 1.2), fg);

    match kind {
        FallbackIconKind::Game => {
            let body = Rect::from_center_size(c, Vec2::new(13.0 * s, 8.0 * s));
            painter.rect_stroke(body, Rounding::same(3.2 * s), stroke);
            let lx = c.x - 3.3 * s;
            painter.line_segment(
                [Pos2::new(lx - 1.8 * s, c.y), Pos2::new(lx + 1.8 * s, c.y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(lx, c.y - 1.8 * s), Pos2::new(lx, c.y + 1.8 * s)],
                stroke,
            );
            painter.circle_filled(Pos2::new(c.x + 2.5 * s, c.y - 1.1 * s), 1.1 * s, fg);
            painter.circle_filled(Pos2::new(c.x + 4.3 * s, c.y + 0.9 * s), 1.1 * s, fg);
        }
        FallbackIconKind::DesktopApp => {
            let win = Rect::from_center_size(c, Vec2::new(12.5 * s, 10.0 * s));
            painter.rect_stroke(win, Rounding::same(2.0 * s), stroke);
            let bar_y = win.top() + 3.2 * s;
            painter.line_segment(
                [Pos2::new(win.left(), bar_y), Pos2::new(win.right(), bar_y)],
                stroke,
            );
        }
        FallbackIconKind::Terminal => {
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.0 * s, c.y - 3.0 * s),
                    Pos2::new(c.x - 1.5 * s, c.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.0 * s, c.y + 3.0 * s),
                    Pos2::new(c.x - 1.5 * s, c.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 0.5 * s, c.y + 3.0 * s),
                    Pos2::new(c.x + 5.0 * s, c.y + 3.0 * s),
                ],
                stroke,
            );
        }
        FallbackIconKind::System => {
            painter.circle_stroke(c, 2.6 * s, stroke);
            for i in 0..6 {
                let angle = (i as f32) * std::f32::consts::TAU / 6.0;
                let p_in = Pos2::new(c.x + 3.6 * s * angle.cos(), c.y + 3.6 * s * angle.sin());
                let p_out = Pos2::new(c.x + 5.5 * s * angle.cos(), c.y + 5.5 * s * angle.sin());
                painter.line_segment([p_in, p_out], stroke);
            }
        }
    }
}
