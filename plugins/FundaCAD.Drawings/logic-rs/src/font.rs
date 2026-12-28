//! The lettering of the files: the bundled monospace face, and what it lacks.

use ttf_parser::Face;

pub struct Font<'a> {
    pub bytes: &'a [u8],
    pub face: Face<'a>,
}

impl<'a> Font<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Font<'a>, String> {
        Ok(Font { bytes, face: Face::parse(bytes, 0).map_err(|e| e.to_string())? })
    }

    pub fn glyph(&self, c: char) -> Option<u16> {
        self.face.glyph_index(c).map(|g| g.0)
    }
}

/// A millimetre length as short as it goes, no exponent and no minus zero.
pub fn n(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0" } else { s }.to_owned()
}
