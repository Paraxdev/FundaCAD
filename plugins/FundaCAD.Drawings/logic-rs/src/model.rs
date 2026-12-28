//! What the document keeps of its drawings.

use serde::{Deserialize, Serialize};

use crate::flat::P;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Standard {
    #[default]
    Iso,
    Ansi,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Projection {
    #[default]
    First,
    Third,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
    Mm,
    In,
}

/// A side of the model, or of the drawing's own front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
    Iso,
}

impl Side {
    pub const ALL: [Side; 7] = [Side::Front, Side::Top, Side::Bottom, Side::Left, Side::Right, Side::Back, Side::Iso];

    pub fn key(self) -> &'static str {
        match self {
            Side::Front => "front",
            Side::Back => "back",
            Side::Left => "left",
            Side::Right => "right",
            Side::Top => "top",
            Side::Bottom => "bottom",
            Side::Iso => "iso",
        }
    }

    pub fn from_key(s: &str) -> Option<Side> {
        Side::ALL.into_iter().find(|v| v.key() == s)
    }
}

/// What a dimension's end holds on to in its view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hold {
    End,
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Along {
    X,
    Y,
    /// The straight way between both ends.
    Free,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub hold: Hold,
    pub at: P,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum What {
    Length {
        a: Anchor,
        b: Anchor,
        along: Along,
    },
    /// A circle by its centre, a diameter when it goes all the way round.
    Round {
        at: P,
        r: f64,
        whole: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dim {
    pub id: u32,
    pub view: Side,
    pub what: What,
    /// Where its text stands in millimetres of the page, x and y each from the view's low edge, from the middle of what
    /// it measures or from the view's high edge as `side` says, so it keeps clear of a view that grows.
    pub off: P,
    pub side: [i8; 2],
    /// The view's bounds when it was set, which tell where its ends went when the model changed.
    pub bounds: [f64; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub side: Side,
    /// How far it was dragged from where the layout puts it, in millimetres of the page.
    #[serde(default)]
    pub shift: P,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Title {
    pub title: String,
    pub number: String,
    pub material: String,
    pub tolerance: String,
    pub drawn: String,
    pub checked: String,
    pub date: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Drawing {
    pub standard: Standard,
    pub paper: String,
    pub upright: bool,
    pub projection: Projection,
    pub unit: Unit,
    pub precision: u8,
    pub comma: bool,
    /// Page length to model length, None for the largest that fits.
    pub scale: Option<[u32; 2]>,
    /// The side of the model the front view shows.
    pub front: Side,
    pub hidden: bool,
    pub centers: bool,
    pub views: Vec<View>,
    pub dims: Vec<Dim>,
    pub title: Title,
}

impl Default for Drawing {
    fn default() -> Self {
        Drawing::new(Standard::Iso)
    }
}

impl Drawing {
    pub fn new(standard: Standard) -> Drawing {
        let iso = standard == Standard::Iso;
        let side = if iso { Side::Left } else { Side::Right };
        Drawing {
            standard,
            paper: if iso { "A3" } else { "B" }.into(),
            upright: false,
            projection: if iso { Projection::First } else { Projection::Third },
            unit: if iso { Unit::Mm } else { Unit::In },
            precision: if iso { 2 } else { 3 },
            comma: false,
            scale: None,
            front: Side::Front,
            hidden: true,
            centers: true,
            views: [Side::Front, Side::Top, side, Side::Iso].map(|side| View { side, shift: [0.0; 2] }).to_vec(),
            dims: Vec::new(),
            title: Title::default(),
        }
    }

    pub fn has(&self, side: Side) -> bool {
        self.views.iter().any(|v| v.side == side)
    }

    /// Adds the view or takes it off with its dimensions.
    pub fn toggle(&mut self, side: Side) {
        if self.has(side) {
            self.views.retain(|v| v.side != side);
            self.dims.retain(|d| d.view != side);
        } else {
            self.views.push(View { side, shift: [0.0; 2] });
        }
    }

    pub fn next_dim(&self) -> u32 {
        self.dims.iter().map(|d| d.id).max().unwrap_or(0) + 1
    }
}

pub const VERSION: u64 = 1;

/// The drawings of a document, as it keeps them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Book {
    pub version: u64,
    pub sheets: Vec<Drawing>,
}

/// None for a document without drawings, an error for one written by a newer version.
pub fn read(json: Option<&str>) -> Result<Option<Book>, String> {
    let Some(json) = json else { return Ok(None) };
    let b: Book = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if b.version > VERSION {
        return Err("newer".into());
    }
    Ok(Some(b).filter(|b| !b.sheets.is_empty()))
}
