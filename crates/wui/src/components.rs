//! Styled parts. Each reads its sizes and colours from the theme and returns what happened to it.

use std::f32::consts::{PI, TAU};

use crate::geom::{Color, Rect};
use crate::scene::Prim;
use crate::text::{Align, TextStyle, Weight};
use crate::ui::{Icon, Ui};

/// A pressed control darkens by this much.
const PRESS_DARKEN: f32 = 0.18;

fn press(ui: &Ui, r: Rect, c: Color) -> Color {
    if ui.pressed(r) { c.darken(PRESS_DARKEN) } else { c }
}

/// A round button with an icon; `caption` is written under it. Returns `true` when tapped.
pub fn icon_button(ui: &mut Ui, center: (f32, f32), diameter: f32, icon: Icon, fill: Color, caption: Option<&str>) -> bool {
    let r = Rect::new(center.0 - diameter / 2.0, center.1 - diameter / 2.0, diameter, diameter);
    let c = press(ui, r, fill);
    ui.scene.circle(center, diameter / 2.0, c);
    let fg = ui.theme.colors.foreground;
    ui.icon(icon, r, diameter / 2.0, fg);
    if let Some(cap) = caption {
        let st = TextStyle { size: ui.theme.text.caption, color: ui.theme.colors.muted, max_lines: 1, ..TextStyle::default() };
        ui.text(cap, &st, center.0 - 28.0, r.bottom() + 4.0, 56.0);
    }
    ui.tapped(r)
}

/// The circle at the start of a row.
pub fn row_icon(ui: &mut Ui, r: Rect, icon: Icon, fill: Color, image_size: f32) {
    let (cx, cy) = r.center();
    ui.scene.circle((cx, cy), r.w / 2.0, fill);
    let fg = ui.theme.colors.foreground;
    match icon {
        Icon::Symbol(_) => ui.icon(icon, r, 20.0, fg),
        Icon::Image(_) | Icon::Mask(_) => {
            ui.icon(icon, Rect::new(cx - image_size / 2.0, cy - image_size / 2.0, image_size, image_size), image_size, fg)
        }
    }
}

/// What a list row shows.
#[derive(Clone, Debug, PartialEq)]
pub struct RowSpec<'s> {
    pub icon: Option<Icon>,
    pub icon_fill: Color,
    /// The icon is a full-size picture, not an icon in a circle.
    pub picture: bool,
    pub label: &'s str,
    pub sub: &'s str,
    pub trailing: Option<Icon>,
    /// Text keeps every line (for reading), instead of two.
    pub full_text: bool,
}

impl Default for RowSpec<'_> {
    fn default() -> Self {
        RowSpec { icon: None, icon_fill: Color::hex("#2B2D3A"), picture: false, label: "", sub: "", trailing: None, full_text: false }
    }
}

pub struct RowResponse {
    pub height: f32,
    pub tapped: bool,
}

/// Height a row will take at `width` (the full screen width; the row is a share of it).
pub fn row_height(ui: &Ui, spec: &RowSpec, width: f32) -> f32 {
    let (rect_w, text_w) = row_widths(ui, spec, width);
    let _ = rect_w;
    let (label, sub) = row_styles(ui, spec);
    let lh = ui.layout(spec.label, &label, text_w).height;
    let sh = if spec.sub.is_empty() { 0.0 } else { ui.layout(spec.sub, &sub, text_w).height };
    let pad = if spec.full_text { 20.0 } else { 12.0 };
    (lh + sh + if spec.full_text && !spec.sub.is_empty() { 2.0 } else { 0.0 } + pad).max(ui.theme.metrics.row_height)
}

fn row_widths(ui: &Ui, spec: &RowSpec, width: f32) -> (f32, f32) {
    let m = &ui.theme.metrics;
    let w = width * m.row_width;
    let lead = if spec.icon.is_some() { m.row_icon + 10.0 } else { 0.0 };
    let trail = match (spec.trailing, spec.picture) {
        (Some(_), true) => 12.0 + 10.0,
        (Some(_), false) => 16.0 + 10.0,
        _ => 0.0,
    };
    (w, w - 10.0 - 14.0 - lead - trail)
}

fn row_styles(ui: &Ui, spec: &RowSpec) -> (TextStyle, TextStyle) {
    let t = &ui.theme;
    let label = TextStyle {
        size: t.text.body,
        weight: Weight::Medium,
        color: t.colors.foreground,
        align: Align::Start,
        max_lines: if spec.full_text { 0 } else { 2 },
        ..TextStyle::default()
    };
    let sub = TextStyle {
        size: t.text.label,
        color: t.colors.muted,
        align: Align::Start,
        max_lines: if spec.full_text { 0 } else { 1 },
        ..TextStyle::default()
    };
    (label, sub)
}

/// How far a row opens to show `n` round actions: 44 vp each, 6 apart, 4 before and 12 after.
pub fn swipe_width(n: usize) -> f32 {
    if n == 0 { 0.0 } else { n as f32 * 44.0 + (n as f32 - 1.0) * 6.0 + 16.0 }
}

/// A list row like the system menus: a rounded card with an icon, up to two lines and a muted line. With
/// `swipe = Some((id, actions))` it swipes left to reveal round `actions` (icon, fill); the second value is the action
/// tapped, if any.
pub fn list_row(ui: &mut Ui, top: f32, spec: &RowSpec, swipe: Option<(u64, &[(Icon, Color)])>) -> (RowResponse, Option<usize>) {
    let width = ui.screen.side;
    let h = row_height(ui, spec, width);
    let (rect_w, text_w) = row_widths(ui, spec, width);
    let x0 = (width - rect_w) / 2.0;
    let base = Rect::new(x0, top, rect_w, h);
    let mut dx = 0.0;
    let mut action = None;
    if let Some((id, actions)) = swipe {
        let open = swipe_width(actions.len());
        dx = ui.swipe_row(id, base, open);
        if dx < -0.5 {
            let shown = (-dx / open).clamp(0.0, 1.0);
            let d = 44.0;
            let mut cx = base.right() - 12.0 - d / 2.0 - (actions.len() as f32 - 1.0) * (d + 6.0);
            for (i, (icon, fill)) in actions.iter().enumerate() {
                let c = (cx, top + h / 2.0);
                ui.scene.circle(c, d / 2.0, fill.with_alpha(shown));
                let r = Rect::new(c.0 - d / 2.0, c.1 - d / 2.0, d, d);
                let fg = ui.theme.colors.foreground.with_alpha(shown);
                let size = if matches!(icon, Icon::Symbol(_)) { 20.0 } else { 24.0 };
                let ir = Rect::new(c.0 - size / 2.0, c.1 - size / 2.0, size, size);
                ui.icon(*icon, if matches!(icon, Icon::Symbol(_)) { r } else { ir }, size, fg);
                if shown > 0.9 && ui.tapped(r) {
                    action = Some(i);
                }
                cx += d + 6.0;
            }
        }
    }
    let r = base.translate(dx, 0.0);
    let card = press(ui, r, ui.theme.colors.card);
    ui.scene.rect(r, card, ui.theme.metrics.row_height / 2.0);
    let m = ui.theme.metrics.clone();
    let mut x = r.x + 10.0;
    if let Some(icon) = spec.icon {
        let ir = Rect::new(x, r.y + (h - m.row_icon) / 2.0, m.row_icon, m.row_icon);
        if spec.picture {
            ui.icon(icon, ir, m.row_icon, Color::WHITE);
        } else {
            row_icon(ui, ir, icon, spec.icon_fill, 23.0);
        }
        x += m.row_icon + 10.0;
    }
    let (label, sub) = row_styles(ui, spec);
    let lh = ui.layout(spec.label, &label, text_w).height;
    let sh = if spec.sub.is_empty() { 0.0 } else { ui.layout(spec.sub, &sub, text_w).height };
    let gap = if spec.full_text && !spec.sub.is_empty() { 2.0 } else { 0.0 };
    let ty = r.y + (h - lh - sh - gap) / 2.0;
    ui.text(spec.label, &label, x, ty, text_w);
    if !spec.sub.is_empty() {
        ui.text(spec.sub, &sub, x, ty + lh + gap, text_w);
    }
    if let Some(t) = spec.trailing {
        let s = if spec.picture { 12.0 } else { 16.0 };
        let tr = Rect::new(r.right() - 14.0 - s, r.y + (h - s) / 2.0, s, s);
        let c = if spec.picture { Color::WHITE } else { ui.theme.colors.muted };
        ui.icon(t, tr, s, c);
    }
    let tapped = action.is_none() && dx > -0.5 && ui.tapped(r);
    (RowResponse { height: h, tapped }, action)
}

/// A full-width pill with a label.
pub fn pill_button(ui: &mut Ui, r: Rect, label: &str, fill: Color) -> bool {
    let c = press(ui, r, fill);
    ui.scene.rect(r, c, r.h / 2.0);
    let st = TextStyle { size: ui.theme.text.label, weight: Weight::Medium, color: ui.theme.colors.foreground, max_lines: 1, ..TextStyle::default() };
    let l = ui.layout(label, &st, r.w);
    ui.scene.text(&l, (r.x, r.y + (r.h - l.height) / 2.0), st.color);
    ui.tapped(r)
}

/// The one action of a screen, a cap of the round display at its bottom edge.
pub fn edge_button(ui: &mut Ui, label: &str, fill: Color) -> bool {
    let side = ui.screen.side;
    let h = 40.0;
    let band = Rect::new(0.0, side - h, side, h);
    let c = press(ui, band, fill);
    ui.scene.push_clip(band);
    // The band is the bottom of a circle as large as the screen, so it follows the screen's edge.
    ui.scene.circle((side / 2.0, side / 2.0), side / 2.0, c);
    ui.scene.pop_clip();
    let st = TextStyle { size: ui.theme.text.body, weight: Weight::Bold, color: ui.theme.colors.foreground, max_lines: 1, ..TextStyle::default() };
    let l = ui.layout(label, &st, side);
    // Raised by 3 vp: the label keeps 6 vp below it inside the band.
    ui.scene.text(&l, (0.0, band.y + (h - l.height - 6.0) / 2.0), st.color);
    ui.tapped(band)
}

/// A short message that takes no touch, centred at `top`.
pub fn chip(ui: &mut Ui, top: f32, text: &str, fill: Color) {
    let st = TextStyle { size: ui.theme.text.label, weight: Weight::Medium, color: ui.theme.colors.foreground, max_lines: 2, ..TextStyle::default() };
    let l = ui.layout(text, &st, 170.0 - 28.0);
    let w = l.width + 28.0;
    let h = l.height + 12.0;
    let x = (ui.screen.side - w) / 2.0;
    ui.scene.rect(Rect::new(x, top, w, h), fill, 16.0);
    ui.scene.text(&l, (x + 14.0 - (170.0 - 28.0 - l.width) / 2.0, top + 6.0), st.color);
}

/// Two tabs in a pill; only the chosen one shows its name. Returns the tab tapped, if any.
pub fn two_tabs(ui: &mut Ui, top: f32, tabs: [(Icon, &str); 2], chosen: usize) -> Option<usize> {
    let t = ui.theme.clone();
    let widths = [if chosen == 0 { 86.0 } else { 40.0 }, if chosen == 1 { 86.0 } else { 40.0 }];
    let total = widths[0] + widths[1] + 4.0;
    let x0 = (ui.screen.side - total) / 2.0;
    ui.scene.rect(Rect::new(x0, top, total, 30.0), t.colors.raised, 15.0);
    let mut x = x0 + 2.0;
    let mut hit = None;
    for (i, (icon, label)) in tabs.iter().enumerate() {
        let r = Rect::new(x, top + 2.0, widths[i], 26.0);
        if i == chosen {
            ui.scene.rect(r, t.colors.primary, 13.0);
            let st = TextStyle { size: t.text.label, weight: Weight::Medium, color: t.colors.foreground, max_lines: 1, align: Align::Start, ..TextStyle::default() };
            let l = ui.layout(label, &st, 80.0);
            let content = 15.0 + 4.0 + l.width;
            let cx = r.x + (r.w - content) / 2.0;
            ui.icon(*icon, Rect::new(cx, r.y, 15.0, 26.0), 15.0, t.colors.foreground);
            ui.scene.text(&l, (cx + 19.0, r.y + (26.0 - l.height) / 2.0), st.color);
        } else {
            ui.icon(*icon, r, 17.0, t.colors.muted);
        }
        // Small to look at, 40 vp to hit.
        let hit_r = Rect::new(r.x, r.y - 7.0, r.w, 40.0);
        if i != chosen && ui.tapped(hit_r) {
            hit = Some(i);
        }
        x += widths[i];
    }
    hit
}

/// A ring showing `value` of `total`, over a faint track.
pub fn progress_ring(ui: &mut Ui, center: (f32, f32), diameter: f32, stroke: f32, value: f32, color: Color) {
    let r = diameter / 2.0;
    let track = ui.theme.colors.foreground.with_alpha(0.12);
    ui.scene.prims.push(Prim::Arc { center, radius: r, width: stroke, start: 0.0, sweep: TAU, color: track });
    let v = value.clamp(0.0, 1.0);
    if v > 0.0 {
        ui.scene.prims.push(Prim::Arc { center, radius: r, width: stroke, start: 0.0, sweep: v * TAU, color });
    }
}

/// A turning arc for "working on it".
pub fn spinner(ui: &mut Ui, center: (f32, f32), diameter: f32, color: Color) {
    let t = ui.now as f32;
    let start = (t * TAU * 0.9) % TAU;
    let sweep = PI * (0.9 + 0.5 * (t * 2.2).sin());
    ui.scene.prims.push(Prim::Arc { center, radius: diameter / 2.0 - 2.0, width: diameter * 0.09, start, sweep, color });
    ui.animate();
}

/// The curved scroll bar at the right edge of scroll area `id`: shown while the content moves, then fades out.
pub fn arc_scrollbar(ui: &mut Ui, id: u64, offset: f32, content: f32, view: f32) {
    if content <= view + 0.5 {
        return;
    }
    const SHOW: f64 = 1.0;
    const FADE: f64 = 0.4;
    let idle = ui.input.scroll_idle(id, ui.now);
    if idle > SHOW + FADE {
        return;
    }
    let alpha = if idle <= SHOW { 1.0 } else { (1.0 - (idle - SHOW) / FADE) as f32 };
    ui.animate();
    let side = ui.screen.side;
    let c = (side / 2.0, side / 2.0);
    let r = side / 2.0 - 4.0;
    // The bar spans 60° of the right edge, centred at 3 o'clock.
    let span = PI / 3.0;
    let start = PI / 2.0 - span / 2.0;
    let frac = (view / content).clamp(0.1, 1.0);
    let pos = (offset / (content - view)).clamp(0.0, 1.0);
    let track = ui.theme.colors.foreground.with_alpha(0.15 * alpha);
    let thumb = ui.theme.colors.foreground.with_alpha(0.6 * alpha);
    ui.scene.prims.push(Prim::Arc { center: c, radius: r, width: 4.0, start, sweep: span, color: track });
    let len = span * frac;
    ui.scene.prims.push(Prim::Arc { center: c, radius: r, width: 4.0, start: start + (span - len) * pos, sweep: len, color: thumb });
}
