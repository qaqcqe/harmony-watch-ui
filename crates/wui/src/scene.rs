//! What a frame draws: a list of primitives in painting order, in vp.

use crate::geom::{Color, Rect};
use crate::text::{FaceId, TextLayout};
use ab_glyph::GlyphId;

#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    /// A rounded rectangle, with an optional inside border.
    Rect { rect: Rect, color: Color, radius: f32, border: f32, border_color: Color },
    /// An arc of a ring: `start` and `sweep` in radians, clockwise from 12 o'clock; round ends.
    Arc { center: (f32, f32), radius: f32, width: f32, start: f32, sweep: f32, color: Color },
    /// A line segment with round ends (a route is many of them).
    Segment { a: (f32, f32), b: (f32, f32), width: f32, color: Color },
    /// A glyph at its pen position `x`, baseline `y`.
    Glyph { face: FaceId, id: GlyphId, x: f32, y: f32, size: f32, color: Color },
    /// An image set with `Renderer::set_image`, drawn into the quad `corners` (top-left, top-right, bottom-left,
    /// bottom-right), so it can turn.
    Image { id: u32, corners: [(f32, f32); 4], opacity: f32 },
    /// An image whose alpha is a mask filled with `color`.
    Mask { id: u32, corners: [(f32, f32); 4], color: Color },
    /// Clip what follows to `rect` until the matching `PopClip`.
    PushClip(Rect),
    PopClip,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Scene {
    pub clear: Color,
    pub prims: Vec<Prim>,
}

impl Scene {
    pub fn new(clear: Color) -> Scene {
        Scene { clear, prims: Vec::new() }
    }

    pub fn rect(&mut self, rect: Rect, color: Color, radius: f32) {
        if color.a > 0.0 && rect.w > 0.0 && rect.h > 0.0 {
            self.prims.push(Prim::Rect { rect, color, radius, border: 0.0, border_color: Color::TRANSPARENT });
        }
    }

    pub fn bordered(&mut self, rect: Rect, color: Color, radius: f32, border: f32, border_color: Color) {
        self.prims.push(Prim::Rect { rect, color, radius, border, border_color });
    }

    pub fn circle(&mut self, center: (f32, f32), radius: f32, color: Color) {
        self.rect(Rect::new(center.0 - radius, center.1 - radius, radius * 2.0, radius * 2.0), color, radius);
    }

    /// Text laid out by `text::layout`, with its box's top-left at `origin`.
    pub fn text(&mut self, layout: &TextLayout, origin: (f32, f32), color: Color) {
        for g in &layout.glyphs {
            self.prims.push(Prim::Glyph { face: g.face, id: g.id, x: origin.0 + g.x, y: origin.1 + g.y, size: g.size, color });
        }
    }

    pub fn image(&mut self, id: u32, rect: Rect, opacity: f32) {
        let (x, y, r, b) = (rect.x, rect.y, rect.right(), rect.bottom());
        self.prims.push(Prim::Image { id, corners: [(x, y), (r, y), (x, b), (r, b)], opacity });
    }

    pub fn mask(&mut self, id: u32, rect: Rect, color: Color) {
        let (x, y, r, b) = (rect.x, rect.y, rect.right(), rect.bottom());
        self.prims.push(Prim::Mask { id, corners: [(x, y), (r, y), (x, b), (r, b)], color });
    }

    pub fn push_clip(&mut self, r: Rect) {
        self.prims.push(Prim::PushClip(r));
    }

    pub fn pop_clip(&mut self) {
        self.prims.push(Prim::PopClip);
    }
}
