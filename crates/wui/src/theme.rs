//! The look as data: colours by role, letter sizes and control sizes. Components read a [`Theme`]; none builds a
//! colour or a size of its own.

use crate::geom::Color;

/// Colours by role.
#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub background: Color,
    pub card: Color,
    pub raised: Color,
    pub foreground: Color,
    pub muted: Color,
    pub primary: Color,
    pub danger: Color,
    pub success: Color,
}

/// Letter sizes (vp) by role.
#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub display: f32,
    pub title: f32,
    pub body: f32,
    pub label: f32,
    pub caption: f32,
}

/// A control size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Size {
    Xs,
    Sm,
    #[default]
    Md,
    Lg,
}

/// A value per [`Size`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BySize<T> {
    pub xs: T,
    pub sm: T,
    pub md: T,
    pub lg: T,
}

impl<T: Copy> BySize<T> {
    pub fn get(&self, s: Size) -> T {
        match s {
            Size::Xs => self.xs,
            Size::Sm => self.sm,
            Size::Md => self.md,
            Size::Lg => self.lg,
        }
    }
}

/// Sizes in vp.
#[derive(Clone, Debug, PartialEq)]
pub struct Metrics {
    /// Height of a control, and the diameter of a round one.
    pub control: BySize<f32>,
    /// Icon size inside a control.
    pub glyph: BySize<f32>,
    /// Gaps: 4, 6, 10, 14 on the watch.
    pub space: [f32; 4],
    /// Smallest touch target.
    pub min_touch: f32,
    /// List rows.
    pub row_height: f32,
    pub row_gap: f32,
    pub row_icon: f32,
    /// Share of the screen width a row takes.
    pub row_width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub colors: Colors,
    pub text: Type,
    pub metrics: Metrics,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::dark()
    }
}

impl Theme {
    /// A dark theme for an OLED watch: black background, white text, a blue primary.
    pub fn dark() -> Theme {
        Theme {
            colors: Colors {
                background: Color::hex("#000000"),
                card: Color::hex("#1C1D24"),
                raised: Color::hex("#2B2D3A"),
                foreground: Color::hex("#FFFFFF"),
                muted: Color::hex("#8E93A0"),
                primary: Color::hex("#3D8BFF"),
                danger: Color::hex("#FF4D45"),
                success: Color::hex("#34A853"),
            },
            text: Type { display: 30.0, title: 20.0, body: 16.0, label: 13.0, caption: 11.0 },
            metrics: Metrics {
                control: BySize { xs: 26.0, sm: 40.0, md: 44.0, lg: 56.0 },
                glyph: BySize { xs: 15.0, sm: 18.0, md: 22.0, lg: 24.0 },
                space: [4.0, 6.0, 10.0, 14.0],
                min_touch: 40.0,
                row_height: 56.0,
                row_gap: 6.0,
                row_icon: 36.0,
                row_width: 0.9,
            },
        }
    }
}

fn luminance(c: Color) -> f32 {
    let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// WCAG contrast ratio of two opaque colours, 1..=21.
pub fn contrast(a: Color, b: Color) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    let (hi, lo) = if x > y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}
