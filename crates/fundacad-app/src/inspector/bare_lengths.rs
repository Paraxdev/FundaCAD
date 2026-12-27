//! What arithmetic typed for a length measures. While the app shows another unit than mm a bare number that stands for a
//! length is one in that unit, and one that only multiplies or divides stays as it is.

#[cfg(test)]
#[path = "bare_lengths_tests.rs"]
mod tests;

use fundacad_core::params::{BinOp, Expr};

/// The powers of length and angle a value has, both 0 for a plain number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Dim {
    pub length: f64,
    pub angle: f64,
}

pub(super) const PLAIN: Dim = Dim { length: 0.0, angle: 0.0 };
pub(super) const LENGTH: Dim = Dim { length: 1.0, angle: 0.0 };
pub(super) const ANGLE: Dim = Dim { length: 0.0, angle: 1.0 };

impl Dim {
    fn plus(self, o: Dim, sign: f64) -> Dim {
        Dim { length: self.length + o.length * sign, angle: self.angle + o.angle * sign }
    }

    fn times(self, by: f64) -> Dim {
        Dim { length: self.length * by, angle: self.angle * by }
    }

    fn near(self, o: Dim) -> bool {
        (self.length - o.length).abs() < 1e-9 && (self.angle - o.angle).abs() < 1e-9
    }

    /// An arc length is an angle times a radius, so an angle beside a length says nothing.
    fn is_length(self) -> bool {
        (self.length - 1.0).abs() < 1e-9
    }
}

pub(super) struct Reader<'a> {
    /// The mm in one of the unit shown.
    pub bare: f64,
    pub dim: &'a dyn Fn(&str) -> Dim,
    pub value: &'a dyn Fn(&Expr) -> Option<f64>,
}

impl Reader<'_> {
    /// `e` with its bare lengths turned to mm, None when it does not come to a length.
    pub fn in_mm(&self, e: Expr) -> Option<Expr> {
        let (e, dim) = self.read(e)?;
        match dim {
            d if d.near(PLAIN) => Some(self.scaled(e, LENGTH)),
            d => d.is_length().then_some(e),
        }
    }

    /// Whether `e` is a plain number, or with `angle` also an angle.
    pub fn comes_to(&self, e: Expr, angle: bool) -> bool {
        self.read(e).is_some_and(|(_, d)| d.near(PLAIN) || (angle && d.near(ANGLE)))
    }

    /// The plain number `e` as one of `dim` in the unit shown.
    fn scaled(&self, e: Expr, dim: Dim) -> Expr {
        let by = self.bare.powf(dim.length);
        if by == 1.0 {
            return e;
        }
        // A saved expression can be opened in a different unit. Keep the conversion factor dimensional.
        let mut factor = Expr::Num { v: self.bare, unit: Some("mm") };
        if dim.length != 1.0 {
            let power = Expr::Num { v: dim.length, unit: None };
            factor = Expr::Bin { op: BinOp::Pow, l: Box::new(factor), r: Box::new(power) };
        }
        Expr::Bin { op: BinOp::Mul, l: Box::new(e), r: Box::new(factor) }
    }

    /// All as the same kind of value, which the plain numbers among them take from the others.
    fn alike(&self, all: Vec<Expr>) -> Option<(Vec<Expr>, Dim)> {
        let all: Vec<(Expr, Dim)> = all.into_iter().map(|e| self.read(e)).collect::<Option<_>>()?;
        let dim = all.iter().map(|a| a.1).find(|d| !d.near(PLAIN)).unwrap_or(PLAIN);
        let same = |d: Dim| d.near(PLAIN) || d.near(dim) || (d.is_length() && dim.is_length());
        let one = |(e, d): (Expr, Dim)| same(d).then(|| if d.near(PLAIN) { self.scaled(e, dim) } else { e });
        Some((all.into_iter().map(one).collect::<Option<_>>()?, dim))
    }

    /// `e` with the bare numbers added to or compared with a length turned to mm, and what it measures.
    fn read(&self, e: Expr) -> Option<(Expr, Dim)> {
        Some(match e {
            Expr::Num { unit, .. } => {
                let dim = match unit {
                    None => PLAIN,
                    Some("deg" | "rad") => ANGLE,
                    Some(_) => LENGTH,
                };
                (e, dim)
            }
            Expr::Ref(ref name) => {
                let dim = (self.dim)(name);
                (e, dim)
            }
            Expr::Neg(e) => {
                let (e, dim) = self.read(*e)?;
                (Expr::Neg(Box::new(e)), dim)
            }
            Expr::Not(e) => (Expr::Not(Box::new(self.read(*e)?.0)), PLAIN),
            Expr::Bin { op, l, r } => {
                let bin = |l, r| Expr::Bin { op, l: Box::new(l), r: Box::new(r) };
                if !matches!(op, BinOp::Mul | BinOp::Div | BinOp::Pow | BinOp::And | BinOp::Or) {
                    let (mut sides, dim) = self.alike(vec![*l, *r])?;
                    let (r, l) = (sides.pop()?, sides.pop()?);
                    return Some((bin(l, r), if op.is_truth() { PLAIN } else { dim }));
                }
                let ((l, a), (r, b)) = (self.read(*l)?, self.read(*r)?);
                let dim = match op {
                    BinOp::Mul => a.plus(b, 1.0),
                    BinOp::Div => a.plus(b, -1.0),
                    BinOp::Pow if !b.near(PLAIN) => return None,
                    BinOp::Pow if a.near(PLAIN) => PLAIN,
                    BinOp::Pow => a.times((self.value)(&r)?),
                    _ => PLAIN,
                };
                (bin(l, r), dim)
            }
            Expr::Call { name, mut args } => match name.as_str() {
                "min" | "max" => {
                    let (args, dim) = self.alike(args)?;
                    (Expr::Call { name, args }, dim)
                }
                "if" if args.len() == 3 => {
                    let (branches, dim) = self.alike(args.split_off(1))?;
                    let asked = self.read(args.pop()?)?.0;
                    let args = std::iter::once(asked).chain(branches).collect();
                    (Expr::Call { name, args }, dim)
                }
                _ => {
                    let args: Vec<(Expr, Dim)> = args.into_iter().map(|e| self.read(e)).collect::<Option<_>>()?;
                    let own = args.first().map_or(PLAIN, |a| a.1);
                    let dim = match name.as_str() {
                        "sin" | "cos" | "tan" => PLAIN,
                        "asin" | "acos" | "atan" => ANGLE,
                        "sqrt" => own.times(0.5),
                        _ => own,
                    };
                    (Expr::Call { name, args: args.into_iter().map(|a| a.0).collect() }, dim)
                }
            },
        })
    }
}
