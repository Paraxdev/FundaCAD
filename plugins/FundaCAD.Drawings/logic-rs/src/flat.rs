//! The engine's outline of the bodies: curves in the model's millimetres, y up.

use std::f64::consts::TAU;

use serde_json::Value;

pub type P = [f64; 2];

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Poly(Vec<P>),
    /// Centre, radius, start angle and sweep in radians, counterclockwise. A whole turn is a circle.
    Arc {
        c: P,
        r: f64,
        a0: f64,
        sweep: f64,
    },
}

impl Curve {
    pub fn is_circle(&self) -> bool {
        matches!(self, Curve::Arc { sweep, .. } if sweep.abs() > TAU - 1e-9)
    }

    pub fn on_arc(c: P, r: f64, a: f64) -> P {
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    }

    /// The curve's points for a writer without arcs, `step` radians apart at most.
    pub fn points(&self, step: f64) -> Vec<P> {
        match self {
            Curve::Poly(p) => p.clone(),
            Curve::Arc { c, r, a0, sweep } => {
                let n = (sweep.abs() / step).ceil().max(2.0) as usize;
                (0..=n).map(|i| Self::on_arc(*c, *r, a0 + sweep * i as f64 / n as f64)).collect()
            }
        }
    }
}

/// One view of the bodies, seen from its direction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat {
    pub visible: Vec<Curve>,
    pub smooth: Vec<Curve>,
    pub hidden: Vec<Curve>,
    /// x, y and radius of the round shapes seen end on.
    pub centers: Vec<[f64; 3]>,
    /// Both ends of the round shapes seen from the side.
    pub axes: Vec<[f64; 4]>,
    /// Left, bottom, right and top.
    pub bounds: [f64; 4],
}

impl Flat {
    pub fn size(&self) -> P {
        [self.bounds[2] - self.bounds[0], self.bounds[3] - self.bounds[1]]
    }

    pub fn middle(&self) -> P {
        [(self.bounds[0] + self.bounds[2]) / 2.0, (self.bounds[1] + self.bounds[3]) / 2.0]
    }
}

fn numbers<const N: usize>(v: &Value) -> Option<[f64; N]> {
    let n: Vec<f64> = v.as_array()?.iter().filter_map(Value::as_f64).collect();
    n.try_into().ok()
}

fn curve(v: &Value) -> Option<Curve> {
    let a = v.as_array()?;
    let n: Vec<f64> = a.iter().skip(1).filter_map(Value::as_f64).collect();
    match (a.first()?.as_str()?, n.as_slice()) {
        ("line" | "poly", n) if n.len() >= 4 => Some(Curve::Poly(n.chunks_exact(2).map(|p| [p[0], p[1]]).collect())),
        ("circle", &[x, y, r]) => Some(Curve::Arc { c: [x, y], r, a0: 0.0, sweep: TAU }),
        ("arc", &[x, y, r, a0, sweep]) => Some(Curve::Arc { c: [x, y], r, a0, sweep }),
        _ => None,
    }
}

/// The views of a body-outline reply, in the order they were asked for.
pub fn views(reply: &str) -> Result<Vec<Flat>, String> {
    let v: Value = serde_json::from_str(reply).map_err(|e| e.to_string())?;
    let list = v.get("views").and_then(Value::as_array).ok_or("the outline holds no views")?;
    Ok(list
        .iter()
        .map(|v| {
            let rows = |k: &str| v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
            let curves = |k: &str| rows(k).iter().filter_map(curve).collect();
            Flat {
                visible: curves("visible"),
                smooth: curves("smooth"),
                hidden: curves("hidden"),
                centers: rows("centers").iter().filter_map(numbers).collect(),
                axes: rows("axes").iter().filter_map(numbers).collect(),
                bounds: v.get("bounds").and_then(numbers).unwrap_or_default(),
            }
        })
        .collect())
}
