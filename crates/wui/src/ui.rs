//! The immediate-mode frame: a screen is a function that draws into a [`Ui`] and asks it whether its parts were
//! tapped. It runs again whenever something changed; nothing keeps a tree between frames.

use crate::geom::{Color, Rect};
use crate::input::{Input, Regions};
use crate::round::Screen;
use crate::scene::{Prim, Scene};
use crate::text::{layout, Align, Fonts, TextLayout, TextStyle, Weight};
use crate::theme::Theme;

/// An icon: a glyph of the system symbol font (its code point), an image set by id drawn as it is, or an image used
/// as a mask and filled with the icon's colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Symbol(u32),
    Image(u32),
    Mask(u32),
}

pub struct Ui<'a> {
    pub theme: &'a Theme,
    pub fonts: &'a Fonts,
    pub screen: Screen,
    pub scene: Scene,
    pub input: &'a mut Input,
    /// Seconds, monotonic.
    pub now: f64,
    taps: Vec<(f32, f32)>,
    regions: Regions,
    /// Actions the screen emitted this frame, for the host.
    pub events: Vec<String>,
    /// A part moves by itself (a spinner, a pulse) and wants the next frame.
    wants_frame: bool,
    scroll_stack: Vec<f32>,
    /// The system's letter size setting: text and symbol sizes are multiplied by it, as ArkUI's `fp` are.
    pub font_scale: f32,
}

impl<'a> Ui<'a> {
    pub fn new(theme: &'a Theme, fonts: &'a Fonts, screen: Screen, input: &'a mut Input, now: f64) -> Ui<'a> {
        let taps = input.take_taps();
        Ui {
            theme,
            fonts,
            screen,
            scene: Scene::new(theme.colors.background),
            input,
            now,
            taps,
            regions: Regions::default(),
            events: Vec::new(),
            wants_frame: false,
            scroll_stack: Vec::new(),
            font_scale: 1.0,
        }
    }

    /// End the frame: hand the input what was laid out, and return the scene, the events and whether another frame
    /// is wanted.
    pub fn finish(self) -> (Scene, Vec<String>, bool) {
        let Ui { input, regions, scene, events, wants_frame, .. } = self;
        input.set_regions(regions);
        input.drawn();
        let again = wants_frame || input.animating();
        (scene, events, again)
    }

    pub fn emit(&mut self, action: impl Into<String>) {
        self.events.push(action.into());
    }

    pub fn animate(&mut self) {
        self.wants_frame = true;
    }

    /// Was `r` tapped this frame? The tap is used up.
    pub fn tapped(&mut self, r: Rect) -> bool {
        if let Some(i) = self.taps.iter().position(|&(x, y)| r.contains(x, y)) {
            self.taps.remove(i);
            return true;
        }
        false
    }

    /// Is the finger down on `r` and not dragging?
    pub fn pressed(&self, r: Rect) -> bool {
        self.input.pressing().is_some_and(|(x, y)| r.contains(x, y))
    }

    // ---- text ----

    pub fn layout(&self, text: &str, style: &TextStyle, width: f32) -> TextLayout {
        if (self.font_scale - 1.0).abs() < 1e-3 {
            return layout(self.fonts, text, style, width);
        }
        let k = self.font_scale;
        let scaled = TextStyle { size: style.size * k, line_height: style.line_height.map(|h| h * k), ..style.clone() };
        layout(self.fonts, text, &scaled, width)
    }

    /// Draw `text` in a box `width` wide with its top at `y`; returns the height used.
    pub fn text(&mut self, text: &str, style: &TextStyle, x: f32, y: f32, width: f32) -> f32 {
        let l = self.layout(text, style, width);
        self.scene.text(&l, (x, y), style.color);
        l.height
    }

    pub fn style(&self, size: f32, weight: Weight, color: Color) -> TextStyle {
        TextStyle { size, weight, color, ..TextStyle::default() }
    }

    // ---- icons ----

    /// Draw `icon` centred in `r`; symbols take `size` vp, images fill `r`.
    pub fn icon(&mut self, icon: Icon, r: Rect, size: f32, color: Color) {
        match icon {
            Icon::Symbol(code) => {
                let size = size * self.font_scale;
                let Some(ch) = char::from_u32(code) else { return };
                let Some(font) = self.fonts.face(crate::text::FaceId::Symbols) else { return };
                use ab_glyph::{Font, ScaleFont};
                let f = font.as_scaled(crate::text::em_scale(font, size));
                let id = f.glyph_id(ch);
                if id.0 == 0 {
                    return;
                }
                // Centre the advance box horizontally and the em box vertically, as a symbol component does.
                let adv = f.h_advance(id);
                let (cx, cy) = r.center();
                let x = cx - adv / 2.0;
                let y = cy + (f.ascent() + f.descent()) / 2.0;
                self.scene.prims.push(Prim::Glyph { face: crate::text::FaceId::Symbols, id, x, y, size, color });
            }
            Icon::Image(id) => self.scene.image(id, r, color.a),
            Icon::Mask(id) => self.scene.mask(id, r, color),
        }
    }

    // ---- scrolling ----

    /// Begin a vertical scroll area over `view`; content drawn until [`Self::end_scroll`] moves with it. Returns
    /// the offset to subtract from content positions.
    pub fn begin_scroll(&mut self, id: u64, view: Rect) -> f32 {
        let off = self.input.scroll_offset(id);
        self.scene.push_clip(view);
        self.scroll_stack.push(off);
        let _ = id;
        off
    }

    /// End the area, telling input how tall the content was.
    pub fn end_scroll(&mut self, id: u64, view: Rect, content_height: f32) {
        self.scene.pop_clip();
        self.scroll_stack.pop();
        self.regions.scroll = Some((id, view, content_height));
    }

    pub fn swipe_row(&mut self, id: u64, r: Rect, open: f32) -> f32 {
        self.regions.swipe_rows.push((id, r, open));
        self.input.swipe_offset(id)
    }

    /// Width usable at `y` on the round screen.
    pub fn width_at(&self, y: f32) -> f32 {
        crate::round::usable_width(&self.screen, y)
    }

    pub fn center_x(&self) -> f32 {
        self.screen.side / 2.0
    }

    pub fn align(&self) -> Align {
        Align::Center
    }
}
