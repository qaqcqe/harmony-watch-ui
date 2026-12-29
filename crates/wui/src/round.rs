//! The round screen: what is visible is the inscribed circle.

/// A screen of `side` × `side` vp; round when `round` is true.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub side: f32,
    pub round: bool,
}

impl Screen {
    pub fn round(side: f32) -> Screen {
        Screen { side, round: true }
    }
    pub fn radius(&self) -> f32 {
        self.side / 2.0
    }
}

/// Width of the visible chord at height `y` (vp from the top); 0 off the screen.
pub fn usable_width(s: &Screen, y: f32) -> f32 {
    if y < 0.0 || y > s.side {
        return 0.0;
    }
    if !s.round {
        return s.side;
    }
    let r = s.radius();
    let d = y - r;
    2.0 * (r * r - d * d).max(0.0).sqrt()
}

/// The widest rectangle of height `h`, centred vertically at `cy`, that stays inside the circle.
pub fn inner_width(s: &Screen, cy: f32, h: f32) -> f32 {
    usable_width(s, cy - h / 2.0).min(usable_width(s, cy + h / 2.0))
}
