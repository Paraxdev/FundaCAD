//! The shapes a freeform body starts as.

use fundacad_freeform::{cuboid, cylinder, plane, sphere, torus, Cage};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    #[default]
    Block,
    Ball,
    Rod,
    Ring,
    Sheet,
}

impl Form {
    pub const ALL: [Form; 5] = [Form::Block, Form::Ball, Form::Rod, Form::Ring, Form::Sheet];

    pub fn id(self) -> &'static str {
        match self {
            Form::Block => "block",
            Form::Ball => "ball",
            Form::Rod => "rod",
            Form::Ring => "ring",
            Form::Sheet => "sheet",
        }
    }

    pub fn from_id(id: &str) -> Form {
        Form::ALL.into_iter().find(|f| f.id() == id).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub form: Form,
    pub sizes: [f64; 3],
    pub counts: [usize; 3],
}

impl Start {
    pub const MOST: usize = 24;

    pub fn new(form: Form) -> Start {
        let (sizes, counts) = match form {
            Form::Block => ([40.0, 40.0, 40.0], [2, 2, 2]),
            Form::Ball => ([40.0, 0.0, 0.0], [2, 0, 0]),
            Form::Rod => ([30.0, 50.0, 0.0], [8, 3, 0]),
            Form::Ring => ([60.0, 16.0, 0.0], [10, 6, 0]),
            Form::Sheet => ([60.0, 60.0, 0.0], [4, 4, 0]),
        };
        Start { form, sizes, counts }
    }

    /// The names of the sizes and of the counts it takes.
    pub fn fields(&self) -> (&'static [&'static str], &'static [&'static str]) {
        match self.form {
            Form::Block => (&["field.length", "field.width", "field.height"], &["X", "Y", "Z"]),
            Form::Ball => (&["field.diameter"], &["freeform.faces"]),
            Form::Rod => (&["field.diameter", "field.height"], &["freeform.around", "freeform.along"]),
            Form::Ring => (&["field.diameter", "field.thickness"], &["freeform.around", "freeform.across"]),
            Form::Sheet => (&["field.length", "field.width"], &["X", "Y"]),
        }
    }

    pub fn least(&self, count: usize) -> usize {
        match (self.form, count) {
            (Form::Rod, 0) => 4,
            (Form::Ring, _) => 3,
            _ => 1,
        }
    }

    /// False when the value does not fit, which leaves it as it was.
    pub fn set_size(&mut self, k: usize, v: f64) -> bool {
        let mut new = *self;
        new.sizes[k] = v;
        let hole = new.form != Form::Ring || new.sizes[0] > 2.0 * new.sizes[1];
        let fits = v.is_finite() && (0.01..=1e5).contains(&v) && hole;
        if fits {
            *self = new;
        }
        fits
    }

    pub fn set_count(&mut self, k: usize, v: f64) -> bool {
        // The ends of a rod only close with an even number around, so an odd one goes on to the next.
        let odd = (self.form, k) == (Form::Rod, 0) && v.rem_euclid(2.0) == 1.0;
        let v = if odd { v + if v > self.counts[k] as f64 { 1.0 } else { -1.0 } } else { v };
        let fits = v.is_finite() && v.fract() == 0.0 && (self.least(k) as f64..=Start::MOST as f64).contains(&v);
        if fits {
            self.counts[k] = v as usize;
        }
        fits
    }

    pub fn open(&self) -> bool {
        self.form == Form::Sheet
    }

    pub fn cage(&self) -> Cage {
        let ([a, b, c], [n, m, o]) = (self.sizes, self.counts);
        match self.form {
            Form::Block => cuboid([a, b, c], [n, m, o]),
            Form::Ball => sphere(a / 2.0, n),
            Form::Rod => cylinder(a / 2.0, b, n, m),
            Form::Ring => torus((a - b) / 2.0, b / 2.0, n, m),
            Form::Sheet => plane([a, b], [n, m]),
        }
    }
}
