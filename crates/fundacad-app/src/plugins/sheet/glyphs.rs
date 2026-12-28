//! The page's lettering as outlines of the app's monospace face, since the text system draws only level text.

use std::sync::OnceLock;

use gpui::{point, px, PathBuilder, Pixels, Point};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// A capital's height and a character's advance in the face, as parts of its em.
pub const CAPITAL: f32 = 0.73;
pub const ADVANCE: f32 = 0.6;

pub fn face() -> &'static Face<'static> {
    static FACE: OnceLock<Face<'static>> = OnceLock::new();
    FACE.get_or_init(|| Face::parse(crate::theme::fonts::MONO_REGULAR, 0).expect("the bundled font reads"))
}

/// The glyphs of `text`, None when the face lacks one of its characters.
pub fn glyphs(text: &str) -> Option<Vec<GlyphId>> {
    text.chars().map(|c| face().glyph_index(c)).collect()
}

/// The width of `text` with capitals `size` high.
pub fn width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * ADVANCE / CAPITAL
}

/// Lays glyphs from a baseline point along a turned line.
pub struct Setter<'a> {
    pub path: &'a mut PathBuilder,
    pub at: Point<Pixels>,
    /// Pixels to one unit of the face.
    pub scale: f32,
    pub turn: (f32, f32),
    pub pen: f32,
}

impl Setter<'_> {
    pub fn set(&mut self, glyphs: &[GlyphId]) {
        for g in glyphs {
            face().outline_glyph(*g, self);
            self.pen += f32::from(face().glyph_hor_advance(*g).unwrap_or(0));
        }
    }

    fn spot(&self, x: f32, y: f32) -> Point<Pixels> {
        let (x, y) = ((x + self.pen) * self.scale, y * self.scale);
        let (sin, cos) = self.turn;
        point(self.at.x + px(x * cos - y * sin), self.at.y - px(x * sin + y * cos))
    }
}

impl OutlineBuilder for Setter<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.spot(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.spot(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.curve_to(self.spot(x, y), self.spot(x1, y1));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path.cubic_bezier_to(self.spot(x, y), self.spot(x1, y1), self.spot(x2, y2));
    }
    fn close(&mut self) {
        self.path.close();
    }
}
