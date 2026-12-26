//! Arithmetic typed for a length while the app shows another unit than mm: a bare number that stands for a length is
//! one in that unit, and one that only multiplies or divides stays as it is.

#[cfg(test)]
#[path = "bare_lengths_tests.rs"]
mod tests;

use fundacad_core::params::{BinOp, Expr};

/// `e` with its bare lengths turned to mm, `bare` mm each. `length` tells whether a parameter is one.
pub(super) fn in_mm(e: Expr, bare: f64, length: &impl Fn(&str) -> bool) -> Expr {
    let (e, is_length) = read(e, bare, length);
    scaled(e, is_length, true, bare)
}

fn scaled(e: Expr, is_length: bool, wanted: bool, bare: f64) -> Expr {
    if is_length || !wanted {
        return e;
    }
    Expr::Bin { op: BinOp::Mul, l: Box::new(e), r: Box::new(Expr::Num { v: bare, unit: None }) }
}

/// `e` with the bare numbers added to or compared with a length turned to mm, and whether it is a length itself.
fn read(e: Expr, bare: f64, length: &impl Fn(&str) -> bool) -> (Expr, bool) {
    let sub = |e: Expr| read(e, bare, length);
    let alike = |all: Vec<Expr>| {
        let all: Vec<(Expr, bool)> = all.into_iter().map(sub).collect();
        let any = all.iter().any(|a| a.1);
        (all.into_iter().map(|(e, is)| scaled(e, is, any, bare)).collect::<Vec<_>>(), any)
    };
    match e {
        Expr::Num { unit, .. } => {
            let is = unit.is_some_and(|u| !matches!(u, "deg" | "rad"));
            (e, is)
        }
        Expr::Ref(ref name) => {
            let is = length(name);
            (e, is)
        }
        Expr::Neg(e) => {
            let (e, is) = sub(*e);
            (Expr::Neg(Box::new(e)), is)
        }
        Expr::Not(e) => (Expr::Not(Box::new(sub(*e).0)), false),
        Expr::Bin { op, l, r } => {
            let bin = |l, r| Expr::Bin { op, l: Box::new(l), r: Box::new(r) };
            if matches!(op, BinOp::Mul | BinOp::Div | BinOp::Pow | BinOp::And | BinOp::Or) {
                let ((l, a), (r, b)) = (sub(*l), sub(*r));
                let is = match op {
                    BinOp::Mul => a || b,
                    BinOp::Div => a != b,
                    BinOp::Pow => a,
                    _ => false,
                };
                return (bin(l, r), is);
            }
            let (mut sides, any) = alike(vec![*l, *r]);
            let r = sides.pop().expect("two sides");
            let l = sides.pop().expect("two sides");
            (bin(l, r), any && !op.is_truth())
        }
        Expr::Call { name, mut args } => match name.as_str() {
            "min" | "max" => {
                let (args, any) = alike(args);
                (Expr::Call { name, args }, any)
            }
            "if" if args.len() == 3 => {
                let (branches, any) = alike(args.split_off(1));
                args = args.into_iter().map(|a| sub(a).0).chain(branches).collect();
                (Expr::Call { name, args }, any)
            }
            _ => {
                let trig = matches!(name.as_str(), "sin" | "cos" | "tan" | "asin" | "acos" | "atan");
                let args: Vec<_> = args.into_iter().map(sub).collect();
                let any = !trig && args.iter().any(|a| a.1);
                (Expr::Call { name, args: args.into_iter().map(|a| a.0).collect() }, any)
            }
        },
    }
}
