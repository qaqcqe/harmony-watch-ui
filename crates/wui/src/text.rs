//! Text: a variable font read as bytes, laid out in lines that fit a width, rasterised for the glyph atlas.
//!
//! Text is composed to NFC first, so Vietnamese letters with stacked marks are single precomposed glyphs and need no
//! shaping beyond advances and kerning.

use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont, VariableFont};
use unicode_normalization::UnicodeNormalization;

use crate::geom::Color;

/// A letter size is an em size, as on every UI platform; ab_glyph's `PxScale` is the font's ascent − descent
/// instead, so convert.
pub fn em_scale<F: Font>(font: &F, px_per_em: f32) -> PxScale {
    match font.units_per_em() {
        Some(upem) if upem > 0.0 => PxScale::from(px_per_em * font.height_unscaled() / upem),
        _ => PxScale::from(px_per_em),
    }
}

/// A weight the kit draws. Each is an instance of the variable font's `wght` axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Weight {
    #[default]
    Regular,
    Medium,
    Bold,
}

impl Weight {
    const ALL: [Weight; 3] = [Weight::Regular, Weight::Medium, Weight::Bold];
    fn wght(self) -> f32 {
        match self {
            Weight::Regular => 400.0,
            Weight::Medium => 500.0,
            Weight::Bold => 700.0,
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}

/// Which font a glyph comes from: a text weight, or the symbol font.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaceId {
    Text(Weight),
    Symbols,
}

/// The text font at each weight, and an optional symbol font.
pub struct Fonts {
    text: [FontRef<'static>; 3],
    symbols: Option<FontRef<'static>>,
}

#[derive(Debug)]
pub struct FontError(pub String);

impl Fonts {
    /// `text` is a variable font with a `wght` axis (a static font works, every weight then looks the same).
    /// The bytes live as long as the program.
    pub fn from_bytes(text: Vec<u8>, symbols: Option<Vec<u8>>) -> Result<Fonts, FontError> {
        let text: &'static [u8] = Box::leak(text.into_boxed_slice());
        let face = |w: Weight| -> Result<FontRef<'static>, FontError> {
            let mut f = FontRef::try_from_slice(text).map_err(|e| FontError(e.to_string()))?;
            f.set_variation(b"wght", w.wght());
            Ok(f)
        };
        let symbols = match symbols {
            Some(b) => {
                let b: &'static [u8] = Box::leak(b.into_boxed_slice());
                Some(FontRef::try_from_slice(b).map_err(|e| FontError(e.to_string()))?)
            }
            None => None,
        };
        Ok(Fonts { text: [face(Weight::Regular)?, face(Weight::Medium)?, face(Weight::Bold)?], symbols })
    }

    pub fn face(&self, id: FaceId) -> Option<&FontRef<'static>> {
        match id {
            FaceId::Text(w) => Some(&self.text[w.index()]),
            FaceId::Symbols => self.symbols.as_ref(),
        }
    }

    /// Height of a line at `size` vp: ascent − descent + line gap.
    pub fn line_height(&self, weight: Weight, size: f32) -> f32 {
        let font = &self.text[weight.index()];
        let f = font.as_scaled(em_scale(font, size));
        f.ascent() - f.descent() + f.line_gap()
    }

    pub fn ascent(&self, weight: Weight, size: f32) -> f32 {
        {
            let font = &self.text[weight.index()];
            font.as_scaled(em_scale(font, size)).ascent()
        }
    }

    /// Does the symbol font have this code point?
    pub fn has_symbol(&self, code: u32) -> bool {
        match (&self.symbols, char::from_u32(code)) {
            (Some(f), Some(c)) => f.glyph_id(c).0 != 0,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    Start,
    #[default]
    Center,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// Letter size in vp.
    pub size: f32,
    pub weight: Weight,
    /// Line height in vp; `None` uses the font's.
    pub line_height: Option<f32>,
    pub align: Align,
    /// 0: no limit.
    pub max_lines: usize,
    pub color: Color,
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle { size: 16.0, weight: Weight::Regular, line_height: None, align: Align::Center, max_lines: 0, color: Color::WHITE }
    }
}

/// A glyph placed in the text's box: `x` is the pen position, `y` the baseline, in vp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub face: FaceId,
    pub id: GlyphId,
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TextLayout {
    pub lines: Vec<Line>,
    pub glyphs: Vec<PlacedGlyph>,
    /// Widest line.
    pub width: f32,
    pub height: f32,
    /// Lines were dropped for `max_lines`.
    pub truncated: bool,
}

struct Shaped {
    ch: char,
    id: GlyphId,
    /// Advance including the kerning with the next glyph.
    adv: f32,
}

fn shape(font: &FontRef<'static>, size: f32, s: &str) -> Vec<Shaped> {
    let f = font.as_scaled(em_scale(font, size));
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::with_capacity(chars.len());
    for (i, &ch) in chars.iter().enumerate() {
        let id = f.glyph_id(ch);
        let mut adv = f.h_advance(id);
        if let Some(&next) = chars.get(i + 1) {
            adv += f.kern(id, f.glyph_id(next));
        }
        out.push(Shaped { ch, id, adv });
    }
    out
}

fn width_of(run: &[Shaped]) -> f32 {
    // The last glyph's kerning is with a glyph that is not on this line.
    run.iter().map(|g| g.adv).sum()
}

/// Cut `run` into lines no wider than `max_width`, at spaces when it can, inside a word when it must.
fn break_lines(run: &[Shaped], max_width: f32) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut w = 0.0;
    let mut last_space: Option<usize> = None;
    let mut i = 0;
    while i < run.len() {
        let g = &run[i];
        if g.ch == '\n' {
            lines.push((start, i));
            start = i + 1;
            w = 0.0;
            last_space = None;
            i += 1;
            continue;
        }
        if g.ch == ' ' {
            last_space = Some(i);
            w += g.adv;
            i += 1;
            continue;
        }
        if w + g.adv > max_width && i > start {
            match last_space {
                Some(sp) if sp > start => {
                    lines.push((start, sp));
                    start = sp + 1;
                }
                _ => {
                    lines.push((start, i));
                    start = i;
                }
            }
            w = width_of(&run[start..i]);
            last_space = None;
            continue;
        }
        w += g.adv;
        i += 1;
    }
    if start < run.len() || run.last().is_some_and(|g| g.ch == '\n') {
        lines.push((start, run.len()));
    }
    // Drop spaces at the edges of each line.
    lines
        .into_iter()
        .map(|(mut a, mut b)| {
            while a < b && run[a].ch == ' ' {
                a += 1;
            }
            while b > a && run[b - 1].ch == ' ' {
                b -= 1;
            }
            (a, b)
        })
        .collect()
}

/// Lay `text` out in a box `max_width` vp wide.
pub fn layout(fonts: &Fonts, text: &str, style: &TextStyle, max_width: f32) -> TextLayout {
    let text: String = text.nfc().collect();
    if text.is_empty() {
        return TextLayout::default();
    }
    let face = FaceId::Text(style.weight);
    let font = &fonts.text[style.weight.index()];
    let run = shape(font, style.size, &text);
    let mut spans = break_lines(&run, max_width.max(1.0));
    let mut truncated = false;
    let mut ellipsis_last = false;
    if style.max_lines > 0 && spans.len() > style.max_lines {
        spans.truncate(style.max_lines);
        truncated = true;
        ellipsis_last = true;
    }
    let ell = shape(font, style.size, "…");
    let space = shape(font, style.size, " ");
    let ell_w = width_of(&ell);
    let line_h = style.line_height.unwrap_or_else(|| fonts.line_height(style.weight, style.size));
    let ascent = fonts.ascent(style.weight, style.size);
    // The text sits in the middle of a taller line, as ArkUI places it.
    let natural = fonts.line_height(style.weight, style.size);
    let lead = (line_h - natural) / 2.0;

    let mut out = TextLayout { truncated, ..TextLayout::default() };
    let n = spans.len();
    for (li, &(a, b)) in spans.iter().enumerate() {
        let mut glyphs: Vec<&Shaped> = run[a..b].iter().collect();
        let mut chars: String = run[a..b].iter().map(|g| g.ch).collect();
        let last = li + 1 == n;
        if last && ellipsis_last {
            // The dropped text continues this line after a space. As the system's text does: fit what can be kept,
            // drop a word that no longer fits whole, keep the space before it, then "…". A line that is a single
            // word is cut inside it.
            glyphs.extend(space.iter());
            chars.push(' ');
            while !glyphs.is_empty() && glyphs.iter().map(|g| g.adv).sum::<f32>() + ell_w > max_width {
                glyphs.pop();
                chars.pop();
            }
            if !chars.ends_with(' ') && chars.trim_end().contains(' ') {
                while !chars.ends_with(' ') {
                    glyphs.pop();
                    chars.pop();
                }
            }
            glyphs.extend(ell.iter());
            chars.push('…');
        }
        let w: f32 = glyphs.iter().map(|g| g.adv).sum();
        let x0 = match style.align {
            Align::Start => 0.0,
            Align::Center => ((max_width - w) / 2.0).max(0.0),
            Align::End => (max_width - w).max(0.0),
        };
        let baseline = li as f32 * line_h + lead + ascent;
        let mut x = x0;
        for g in glyphs {
            out.glyphs.push(PlacedGlyph { face, id: g.id, x, y: baseline, size: style.size });
            x += g.adv;
        }
        out.width = out.width.max(w);
        out.lines.push(Line { text: chars, width: w });
    }
    out.height = n as f32 * line_h;
    out
}

/// One symbol glyph (an icon) of `size` vp, centred on its box.
pub fn symbol(fonts: &Fonts, code: u32, size: f32) -> Option<PlacedGlyph> {
    let f = fonts.symbols.as_ref()?;
    let id = f.glyph_id(char::from_u32(code)?);
    if id.0 == 0 {
        return None;
    }
    Some(PlacedGlyph { face: FaceId::Symbols, id, x: 0.0, y: 0.0, size })
}

/// A glyph's coverage, one byte per pixel, and where its top-left sits from the pen position (px).
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub coverage: Vec<u8>,
}

/// Rasterise glyph `id` of `face` at `px` device pixels.
pub fn rasterize(fonts: &Fonts, face: FaceId, id: GlyphId, px: f32) -> Option<Raster> {
    let font = fonts.face(face)?;
    let glyph = id.with_scale(em_scale(font, px));
    let outline = font.outline_glyph(glyph)?;
    let b = outline.px_bounds();
    let (w, h) = (b.width().ceil() as u32, b.height().ceil() as u32);
    if w == 0 || h == 0 {
        return None;
    }
    let mut coverage = vec![0u8; (w * h) as usize];
    outline.draw(|x, y, c| {
        if x < w && y < h {
            coverage[(y * w + x) as usize] = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    });
    Some(Raster { width: w, height: h, left: b.min.x.floor() as i32, top: b.min.y.floor() as i32, coverage })
}

impl Weight {
    pub fn all() -> [Weight; 3] {
        Weight::ALL
    }
}
