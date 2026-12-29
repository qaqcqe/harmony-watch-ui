//! Points, rectangles and colours, in logical pixels (vp).

/// A colour, straight (not premultiplied) RGBA in 0..=1, sRGB encoded.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub const BLACK: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    pub const WHITE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

    /// `#RRGGBB`, or ArkUI's `#AARRGGBB`. Anything else is magenta, so a typo shows on screen.
    pub fn hex(s: &str) -> Color {
        let h = s.trim_start_matches('#');
        let v = u32::from_str_radix(h, 16).unwrap_or(0xFF00FF);
        let byte = |shift: u32| ((v >> shift) & 0xFF) as f32 / 255.0;
        match h.len() {
            6 => Color { r: byte(16), g: byte(8), b: byte(0), a: 1.0 },
            8 => Color { a: byte(24), r: byte(16), g: byte(8), b: byte(0) },
            _ => Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 },
        }
    }

    pub fn rgba8(self) -> [u8; 4] {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [q(self.r), q(self.g), q(self.b), q(self.a)]
    }

    pub fn with_alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }

    /// Darker by `amount` (0..=1), for a pressed fill.
    pub fn darken(self, amount: f32) -> Color {
        let k = 1.0 - amount;
        Color { r: self.r * k, g: self.g * k, b: self.b * k, a: self.a }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn translate(&self, dx: f32, dy: f32) -> Rect {
        Rect { x: self.x + dx, y: self.y + dy, ..*self }
    }
    pub fn inset(&self, l: f32, t: f32, r: f32, b: f32) -> Rect {
        Rect { x: self.x + l, y: self.y + t, w: (self.w - l - r).max(0.0), h: (self.h - t - b).max(0.0) }
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        Rect { x, y, w: (r - x).max(0.0), h: (b - y).max(0.0) }
    }
}
