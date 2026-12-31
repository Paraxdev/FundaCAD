//! The shapes a freeform body starts as.

use fundacad_freeform::{cuboid, cylinder, plane, sphere, torus, Cage, P3};

use super::drawn::{self, Drawn, From};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    #[default]
    Block,
    Ball,
    Rod,
    Ring,
    Sheet,
    Extrusion,
    Revolution,
    Pipe,
}

impl Form {
    pub const ALL: [Form; 8] =
        [Form::Block, Form::Ball, Form::Rod, Form::Ring, Form::Sheet, Form::Extrusion, Form::Revolution, Form::Pipe];

    pub fn id(self) -> &'static str {
        match self {
            Form::Block => "block",
            Form::Ball => "ball",
            Form::Rod => "rod",
            Form::Ring => "ring",
            Form::Sheet => "sheet",
            Form::Extrusion => "extrusion",
            Form::Revolution => "revolution",
            Form::Pipe => "pipe",
        }
    }

    pub fn from_id(id: &str) -> Form {
        Form::ALL.into_iter().find(|f| f.id() == id).unwrap_or_default()
    }

    /// Made from a sketch.
    pub fn drawn(self) -> bool {
        matches!(self, Form::Extrusion | Form::Revolution | Form::Pipe)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub form: Form,
    pub sizes: [f64; 3],
    pub counts: [usize; 3],
    pub from: From,
    /// The fewest points that keep the corners of what was drawn.
    pub least: usize,
    /// What was drawn takes points two at a time.
    pub even: bool,
}

impl Start {
    pub const MOST: usize = 24;
    const MOST_DRAWN: usize = 96;

    pub fn new(form: Form) -> Start {
        let (sizes, counts) = match form {
            Form::Block => ([40.0, 40.0, 40.0], [2, 2, 2]),
            Form::Ball => ([40.0, 0.0, 0.0], [2, 0, 0]),
            Form::Rod => ([30.0, 50.0, 0.0], [8, 3, 0]),
            Form::Ring => ([60.0, 16.0, 0.0], [10, 6, 0]),
            Form::Sheet => ([60.0, 60.0, 0.0], [4, 4, 0]),
            // `drawn::with` sets the sizes and counts that go by the sketch.
            Form::Extrusion => ([0.0; 3], [0, 2, 0]),
            Form::Revolution => ([360.0, 0.0, 0.0], [0, 8, 0]),
            Form::Pipe => ([0.0; 3], [0, 8, 0]),
        };
        Start { form, sizes, counts, from: From::default(), least: 1, even: false }
    }

    /// The names of the sizes and of the counts it takes.
    pub fn fields(&self) -> (&'static [&'static str], &'static [&'static str]) {
        match self.form {
            Form::Block => (&["field.length", "field.width", "field.height"], &["X", "Y", "Z"]),
            Form::Ball => (&["field.diameter"], &["freeform.faces"]),
            Form::Rod => (&["field.diameter", "field.height"], &["freeform.around", "freeform.along"]),
            Form::Ring => (&["field.diameter", "field.thickness"], &["freeform.around", "freeform.across"]),
            Form::Sheet => (&["field.length", "field.width"], &["X", "Y"]),
            Form::Extrusion => (&["field.height"], &["freeform.outline", "freeform.along"]),
            Form::Revolution => (&["field.angle"], &["freeform.outline", "freeform.around"]),
            Form::Pipe => (&["field.diameter"], &["freeform.along", "freeform.around"]),
        }
    }

    pub fn least(&self, count: usize) -> usize {
        match (self.form, count) {
            (Form::Rod, 0) => 4,
            (Form::Ring, _) | (Form::Revolution | Form::Pipe, 1) => 3,
            (f, 0) if f.drawn() => self.least,
            _ => 1,
        }
    }

    pub fn most(&self, count: usize) -> usize {
        if self.form.drawn() && count == 0 {
            Start::MOST_DRAWN.max(self.least)
        } else {
            Start::MOST
        }
    }

    /// False when the value does not fit, which leaves it as it was.
    pub fn set_size(&mut self, k: usize, v: f64) -> bool {
        let mut new = *self;
        new.sizes[k] = v;
        let fits = match self.form {
            Form::Revolution => (1.0..=360.0).contains(&v),
            Form::Extrusion => (0.01..=1e5).contains(&v.abs()),
            Form::Ring => (0.01..=1e5).contains(&v) && new.sizes[0] > 2.0 * new.sizes[1],
            _ => (0.01..=1e5).contains(&v),
        };
        if fits {
            *self = new;
        }
        fits
    }

    pub fn set_count(&mut self, k: usize, v: f64) -> bool {
        // The ends of a rod only close with an even number around, so an odd one goes on to the next.
        let pairs = k == 0 && (self.form == Form::Rod || self.even);
        let odd = pairs && v.rem_euclid(2.0) == 1.0;
        let v = if odd { v + if v > self.counts[k] as f64 { 1.0 } else { -1.0 } } else { v };
        let fits = v.is_finite() && v.fract() == 0.0 && (self.least(k) as f64..=self.most(k) as f64).contains(&v);
        if fits {
            self.counts[k] = v as usize;
        }
        fits
    }

    pub fn open(&self) -> bool {
        self.form == Form::Sheet
    }

    /// The cage round its own middle and where that is, or the text key of what is missing.
    pub fn cage(&self, sketches: &[Drawn]) -> Result<(Cage, P3), &'static str> {
        let ([a, b, c], [n, m, o]) = (self.sizes, self.counts);
        let cage = match self.form {
            Form::Block => cuboid([a, b, c], [n, m, o]),
            Form::Ball => sphere(a / 2.0, n),
            Form::Rod => cylinder(a / 2.0, b, n, m),
            Form::Ring => torus((a - b) / 2.0, b / 2.0, n, m),
            Form::Sheet => plane([a, b], [n, m]),
            Form::Extrusion | Form::Revolution | Form::Pipe => return drawn::cage(self, sketches),
        };
        Ok((cage, [0.0; 3]))
    }
}
