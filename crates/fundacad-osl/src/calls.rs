//! The functions the language brings along, worked out to steps.

use std::rc::Rc;

use crate::ast::*;
use crate::flat::{One, Two, V};
use crate::run::{wider, Run, Val, VECTOR};
use crate::{Result, Why};

const COLOR: Ty = Ty::Triple(Triple::Color);
const TEXTURES: [&str; 7] =
    ["texture", "texture3d", "environment", "gettextureinfo", "pointcloud_search", "pointcloud_get", "dict_find"];
const CLOSURES: [&str; 36] = [
    "diffuse",
    "oren_nayar",
    "oren_nayar_diffuse_bsdf",
    "burley_diffuse_bsdf",
    "dielectric_bsdf",
    "conductor_bsdf",
    "generalized_schlick_bsdf",
    "translucent_bsdf",
    "transparent_bsdf",
    "subsurface_bssrdf",
    "sheen_bsdf",
    "uniform_edf",
    "layer",
    "phong",
    "ward",
    "microfacet",
    "microfacet_ggx",
    "microfacet_beckmann",
    "ashikhmin_velvet",
    "ashikhmin_shirley",
    "reflection",
    "refraction",
    "translucent",
    "transparent",
    "emission",
    "background",
    "holdout",
    "debug",
    "subsurface",
    "bssrdf",
    "diffuse_ramp",
    "phong_ramp",
    "diffuse_toon",
    "glossy_toon",
    "hair_reflection",
    "hair_transmission",
];
const REFUSED: [&str; 16] = [
    "Dx",
    "Dy",
    "Dz",
    "area",
    "surfacearea",
    "calculatenormal",
    "pnoise",
    "psnoise",
    "splineinverse",
    "blackbody",
    "wavelength_color",
    "trace",
    "getmessage",
    "setmessage",
    "regex_match",
    "regex_search",
];

/// The cubic each four knots give, by the powers of the place between the middle two, the third first, and how many
/// knots the next piece lies on.
type Basis = ([[f32; 4]; 4], usize);

fn basis(name: &str) -> Option<Basis> {
    const S: f32 = 1.0 / 6.0;
    Some(match name {
        "catmull-rom" => {
            ([[-0.5, 1.5, -1.5, 0.5], [1.0, -2.5, 2.0, -0.5], [-0.5, 0.0, 0.5, 0.0], [0.0, 1.0, 0.0, 0.0]], 1)
        }
        "bezier" => ([[-1.0, 3.0, -3.0, 1.0], [3.0, -6.0, 3.0, 0.0], [-3.0, 3.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]], 3),
        "bspline" => ([[-S, 0.5, -0.5, S], [0.5, -1.0, 0.5, 0.0], [-0.5, 0.0, 0.5, 0.0], [S, 4.0 * S, S, 0.0]], 1),
        "hermite" => ([[2.0, 1.0, -2.0, 1.0], [-3.0, -2.0, 3.0, -1.0], [0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]], 2),
        "linear" => ([[0.0; 4], [0.0; 4], [0.0, -1.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0]], 1),
        "constant" => ([[0.0; 4], [0.0; 4], [0.0; 4], [0.0, 1.0, 0.0, 0.0]], 1),
        _ => return None,
    })
}

/// Where the second and third of three noises lie from the first.
const APART: [[f32; 3]; 3] = [[0.0; 3], [73.13, 31.71, 19.37], [-41.93, 57.29, 101.61]];

struct Args<'a> {
    name: &'a str,
    exprs: &'a [Expr],
    vals: Vec<Val>,
}

impl Run<'_> {
    pub fn builtin(&mut self, name: &str, args: &[Expr], want: Option<Ty>) -> Result<Val> {
        let line = self.line;
        if CLOSURES.contains(&name) {
            return self.fail(Why::Closure(name.into()));
        }
        if TEXTURES.contains(&name) {
            return self.fail(Why::Texture(name.into()));
        }
        if REFUSED.contains(&name) {
            return self.fail(Why::Unsupported(name.into()));
        }
        if matches!(name, "printf" | "fprintf" | "warning" | "error") {
            return Ok(Val::None);
        }
        if name == "isconnected" {
            let wired = matches!(args, [Expr { e: E::Name(n), .. }] if self.is_wired(n));
            return Ok(self.int(wired));
        }
        let mut vals = vec![];
        for a in args {
            vals.push(self.eval(a, None)?);
        }
        self.line = line;
        let known: Vec<_> = vals.iter().map_while(|v| self.whole(v)).collect();
        let whole = match (name, &known[..]) {
            _ if known.len() < vals.len() => None,
            ("abs" | "fabs", [x]) => Some(x.wrapping_abs()),
            ("mod" | "fmod", [_, 0]) => Some(0),
            ("mod", [x, y]) => Some(x.wrapping_sub(y.wrapping_mul((f64::from(*x) / f64::from(*y)).floor() as i32))),
            ("fmod", [x, y]) => Some(x.wrapping_rem(*y)),
            _ => None,
        };
        if let Some(i) = whole {
            return Ok(self.int_val(i));
        }
        let vals = vals.into_iter().map(|v| self.plain(v)).collect();
        let mut a = Args { name, exprs: args, vals };
        if let Some(v) = self.each(&a)? {
            return Ok(v);
        }
        if let Some(v) = self.vectors(&mut a)? {
            return Ok(v);
        }
        self.others(a, want)
    }

    fn int(&mut self, x: bool) -> Val {
        Val::Num(Ty::Int, self.b.num(f32::from(u8::from(x))))
    }

    fn wrong<R>(&self, a: &Args) -> Result<R> {
        self.fail(Why::Arguments(a.name.into()))
    }

    /// The values of arguments that all are numbers, and the type they come to together.
    fn nums<const N: usize>(&mut self, a: &Args) -> Result<(Ty, [V; N])> {
        let (mut ty, mut out) = (Ty::Int, [0; N]);
        if a.vals.len() != N {
            return self.wrong(a);
        }
        for (o, v) in out.iter_mut().zip(&a.vals) {
            let Val::Num(t, v) = v else { return self.wrong(a) };
            (ty, *o) = (wider(ty, *t), *v);
        }
        Ok((ty, out))
    }

    /// The functions that take each of three numbers alone.
    fn each(&mut self, a: &Args) -> Result<Option<Val>> {
        use std::f32::consts::*;
        let real = |t: Ty| if t == Ty::Int { Ty::Float } else { t };
        let one = |o: One| -> Option<One> { Some(o) };
        let plain = match a.name {
            "abs" | "fabs" => one(One::Abs),
            "sign" => one(One::Sign),
            "floor" => one(One::Floor),
            "ceil" => one(One::Ceil),
            "round" => one(One::Round),
            "trunc" => one(One::Trunc),
            "sqrt" => one(One::Sqrt),
            "sin" => one(One::Sin),
            "cos" => one(One::Cos),
            "tan" => one(One::Tan),
            _ => None,
        };
        if let Some(o) = plain {
            let (t, [x]) = self.nums(a)?;
            let v = self.b.one(o, x);
            return Ok(Some(Val::Num(if o == One::Abs { t } else { real(t) }, v)));
        }
        let (t, v) = match (a.name, a.vals.len()) {
            ("radians" | "degrees", _) => {
                let (t, [x]) = self.nums(a)?;
                let by = if a.name == "radians" { PI / 180.0 } else { 180.0 / PI };
                (t, self.b.scale(x, by, [0.0; 3]))
            }
            ("inversesqrt", _) => {
                let (t, [x]) = self.nums(a)?;
                let r = self.b.one(One::Sqrt, x);
                let one = self.b.num(1.0);
                (t, self.b.two(Two::Div, one, r))
            }
            ("cbrt", _) => {
                let (t, [x]) = self.nums(a)?;
                let (s, m, third) = (self.b.one(One::Sign, x), self.b.one(One::Abs, x), self.b.num(1.0 / 3.0));
                let r = self.b.two(Two::Pow, m, third);
                (t, self.b.two(Two::Mul, s, r))
            }
            ("log" | "log2" | "log10" | "ln", 1) => {
                let (t, [x]) = self.nums(a)?;
                let by = match a.name {
                    "log2" => LOG2_E,
                    "log10" => LOG10_E,
                    _ => 1.0,
                };
                let l = self.b.one(One::Log, x);
                (t, self.b.scale(l, by, [0.0; 3]))
            }
            ("log", _) => {
                let (t, [x, base]) = self.nums(a)?;
                let (x, base) = (self.b.one(One::Log, x), self.b.one(One::Log, base));
                (t, self.b.two(Two::Div, x, base))
            }
            ("exp" | "exp2" | "exp10" | "expm1", _) => {
                let (t, [x]) = self.nums(a)?;
                let base = match a.name {
                    "exp2" => 2.0,
                    "exp10" => 10.0,
                    _ => E,
                };
                let v = self.power(base, x);
                (t, if a.name == "expm1" { self.b.scale(v, 1.0, [-1.0; 3]) } else { v })
            }
            ("sinh" | "cosh" | "tanh", _) => {
                let (t, [x]) = self.nums(a)?;
                let minus = self.b.scale(x, -1.0, [0.0; 3]);
                let (up, down) = (self.power(E, x), self.power(E, minus));
                let (s, c) = (self.b.two(Two::Sub, up, down), self.b.two(Two::Add, up, down));
                (
                    t,
                    match a.name {
                        "sinh" => self.b.scale(s, 0.5, [0.0; 3]),
                        "cosh" => self.b.scale(c, 0.5, [0.0; 3]),
                        _ => self.b.two(Two::Div, s, c),
                    },
                )
            }
            ("asin" | "acos", _) => {
                let (t, [x]) = self.nums(a)?;
                let (lo, hi) = (self.b.num(-1.0), self.b.num(1.0));
                let x = self.b.two(Two::Max, x, lo);
                let x = self.b.two(Two::Min, x, hi);
                let xx = self.b.two(Two::Mul, x, x);
                let rest = self.b.scale(xx, -1.0, [1.0; 3]);
                let y = self.b.one(One::Sqrt, rest);
                (t, if a.name == "asin" { self.b.two(Two::Atan2, x, y) } else { self.b.two(Two::Atan2, y, x) })
            }
            ("atan", 1) => {
                let (t, [x]) = self.nums(a)?;
                let one = self.b.num(1.0);
                (t, self.b.two(Two::Atan2, x, one))
            }
            ("atan2" | "atan", _) => {
                let (t, [y, x]) = self.nums(a)?;
                (t, self.b.two(Two::Atan2, y, x))
            }
            ("pow", _) => {
                let (t, [x, y]) = self.nums(a)?;
                (t, self.raise(x, y))
            }
            ("mod", _) => {
                let (t, [x, y]) = self.nums(a)?;
                return Ok(Some(Val::Num(t, self.b.two(Two::Mod, x, y))));
            }
            ("fmod", _) => {
                let (t, [x, y]) = self.nums(a)?;
                return Ok(Some(Val::Num(t, self.left_over(x, y, t == Ty::Int))));
            }
            ("min" | "max", _) => {
                let (t, [x, y]) = self.nums(a)?;
                return Ok(Some(Val::Num(t, self.b.two(if a.name == "min" { Two::Min } else { Two::Max }, x, y))));
            }
            ("clamp", _) => {
                let (t, [x, lo, hi]) = self.nums(a)?;
                let v = self.b.two(Two::Max, x, lo);
                return Ok(Some(Val::Num(t, self.b.two(Two::Min, v, hi))));
            }
            ("mix", _) => {
                let (t, [x, y, by]) = self.nums(a)?;
                (t, self.blend(x, y, by))
            }
            ("aastep", _) => {
                let (t, [edge, x]) = self.nums(a)?;
                let wide = self.b.wide(x);
                if self.b.known(wide) == Some([0.0; 3]) {
                    let v = self.b.two(Two::Less, x, edge);
                    return Ok(Some(Val::Num(real(t), self.b.not(v))));
                }
                let (past, half) = (self.b.two(Two::Sub, x, edge), self.b.num(0.5));
                let by = self.b.two(Two::Div, past, wide);
                let by = self.b.two(Two::Add, by, half);
                (t, self.b.one(One::Hold, by))
            }
            ("step", _) => {
                let (t, [edge, x]) = self.nums(a)?;
                let v = self.b.two(Two::Less, x, edge);
                (t, self.b.not(v))
            }
            ("smoothstep" | "linearstep", _) => {
                let (t, [lo, hi, x]) = self.nums(a)?;
                if lo == hi {
                    let v = self.b.two(Two::Less, x, lo);
                    return Ok(Some(Val::Num(real(t), self.b.not(v))));
                }
                let (by, wide) = (self.b.two(Two::Sub, x, lo), self.b.two(Two::Sub, hi, lo));
                let by = self.b.two(Two::Div, by, wide);
                let by = self.b.one(One::Hold, by);
                if a.name == "linearstep" {
                    (t, by)
                } else {
                    let (square, less) = (self.b.two(Two::Mul, by, by), self.b.scale(by, -2.0, [3.0; 3]));
                    (t, self.b.two(Two::Mul, square, less))
                }
            }
            ("isnan" | "isinf", _) => return Ok(Some(self.int(false))),
            ("isfinite", _) => return Ok(Some(self.int(true))),
            ("filterwidth", _) => {
                let (t, [x]) = self.nums(a)?;
                (t, self.b.wide(x))
            }
            _ => return Ok(None),
        };
        Ok(Some(Val::Num(real(t), v)))
    }

    fn power(&mut self, base: f32, x: V) -> V {
        let base = self.b.num(base);
        self.b.two(Two::Pow, base, x)
    }

    /// `x` to the power `y`. A known whole one keeps what is below 0, a small one by multiplying.
    fn raise(&mut self, x: V, y: V) -> V {
        let whole = self.b.known(y).filter(|k| k[0] == k[1] && k[1] == k[2]).map(|k| k[0]);
        match whole {
            Some(n) if n.fract() == 0.0 && (2.0..=8.0).contains(&n) => {
                let (mut n, mut by, mut out) = (n as u32, x, None);
                while n > 0 {
                    if n & 1 == 1 {
                        out = Some(out.map_or(by, |o| self.b.two(Two::Mul, o, by)));
                    }
                    n >>= 1;
                    if n > 0 {
                        by = self.b.two(Two::Mul, by, by);
                    }
                }
                out.unwrap_or(x)
            }
            Some(1.0) => x,
            Some(n) if n.fract() == 0.0 && n < 0.0 => {
                let up = self.b.num(-n);
                let (one, under) = (self.b.num(1.0), self.raise(x, up));
                self.b.two(Two::Div, one, under)
            }
            Some(n) if n.fract() == 0.0 && n > 8.0 => {
                let size = self.b.one(One::Abs, x);
                let v = self.b.two(Two::Pow, size, y);
                if n % 2.0 == 0.0 {
                    return v;
                }
                let sign = self.b.one(One::Sign, x);
                self.b.two(Two::Mul, v, sign)
            }
            _ => self.b.two(Two::Pow, x, y),
        }
    }

    /// From `a` to `b` by `t`, which may differ for each of the three.
    fn blend(&mut self, a: V, b: V, t: V) -> V {
        if self.b.is_even(t) {
            return self.b.mix(a, b, t);
        }
        let by = self.b.two(Two::Sub, b, a);
        let by = self.b.two(Two::Mul, by, t);
        self.b.two(Two::Add, a, by)
    }

    fn vectors(&mut self, a: &mut Args) -> Result<Option<Val>> {
        let n = a.vals.len();
        let kind = match a.vals.iter().find(|v| !matches!(v, Val::Str(_))) {
            Some(Val::Num(t @ Ty::Triple(_), _)) => *t,
            _ => VECTOR,
        };
        let float = |v| Ok(Some(Val::Num(Ty::Float, v)));
        let triple = |v| Ok(Some(Val::Num(kind, v)));
        match (a.name, n) {
            ("dot", _) => {
                let (_, [x, y]) = self.nums(a)?;
                float(self.b.dot(x, y))
            }
            ("cross", _) => {
                let (_, [x, y]) = self.nums(a)?;
                triple(self.b.two(Two::Cross, x, y))
            }
            ("length", _) => {
                let (_, [x]) = self.nums(a)?;
                float(self.b.length(x))
            }
            ("normalize", _) => {
                let (_, [x]) = self.nums(a)?;
                triple(self.b.one(One::Unit, x))
            }
            ("distance", 2) => {
                let (_, [x, y]) = self.nums(a)?;
                let d = self.b.two(Two::Sub, x, y);
                float(self.b.length(d))
            }
            // From the line between the first two.
            ("distance", _) => {
                let (_, [x, y, p]) = self.nums(a)?;
                let (way, to) = (self.b.two(Two::Sub, y, x), self.b.two(Two::Sub, p, x));
                let (along, long) = (self.b.dot(to, way), self.b.dot(way, way));
                let t = self.b.two(Two::Div, along, long);
                let t = self.b.one(One::Hold, t);
                let at = self.b.two(Two::Mul, way, t);
                let off = self.b.two(Two::Sub, to, at);
                float(self.b.length(off))
            }
            ("hypot", 3) => {
                let (_, [x, y, z]) = self.nums(a)?;
                let v = self.b.join(x, y, z);
                float(self.b.length(v))
            }
            ("hypot", _) => {
                let (_, [x, y]) = self.nums(a)?;
                let zero = self.b.num(0.0);
                let v = self.b.join(x, y, zero);
                float(self.b.length(v))
            }
            ("faceforward", _) => {
                if n == 2 {
                    a.vals.push(a.vals[0].clone());
                }
                let (_, [x, i, to]) = self.nums(a)?;
                let (d, zero) = (self.b.dot(i, to), self.b.num(0.0));
                let away = self.b.two(Two::Less, d, zero);
                let back = self.b.scale(x, -1.0, [0.0; 3]);
                triple(self.b.pick(back, x, away))
            }
            ("reflect", _) => {
                let (_, [i, x]) = self.nums(a)?;
                triple(self.mirrored(i, x))
            }
            ("refract", _) => {
                let (_, [i, x, eta]) = self.nums(a)?;
                triple(self.refracted(i, x, eta))
            }
            ("fresnel", 5 | 7) => {
                self.fresnel(a)?;
                Ok(Some(Val::None))
            }
            ("luminance", _) => {
                let (_, [x]) = self.nums(a)?;
                float(self.b.weigh(x, [0.2126, 0.7152, 0.0722]))
            }
            ("rotate", 3 | 4) => {
                let around = if n == 4 { a.vals.pop() } else { None };
                let (_, [p, angle, from]) = self.nums(a)?;
                let v = match around {
                    None => self.turned(p, angle, from),
                    Some(to) => {
                        let to = self.triple(to)?;
                        let (axis, off) = (self.b.two(Two::Sub, to, from), self.b.two(Two::Sub, p, from));
                        let v = self.turned(off, angle, axis);
                        self.b.two(Two::Add, v, from)
                    }
                };
                triple(v)
            }
            _ => Ok(None),
        }
    }

    fn mirrored(&mut self, i: V, n: V) -> V {
        let d = self.b.dot(i, n);
        let twice = self.b.scale(d, 2.0, [0.0; 3]);
        let by = self.b.two(Two::Mul, n, twice);
        self.b.two(Two::Sub, i, by)
    }

    /// 0 where all of it is thrown back.
    fn refracted(&mut self, i: V, n: V, eta: V) -> V {
        let d = self.b.dot(i, n);
        let dd = self.b.two(Two::Mul, d, d);
        let rest = self.b.not(dd);
        let ee = self.b.two(Two::Mul, eta, eta);
        let k = self.b.two(Two::Mul, ee, rest);
        let k = self.b.not(k);
        let (root, zero) = (self.b.one(One::Sqrt, k), self.b.num(0.0));
        let along = self.b.two(Two::Mul, eta, d);
        let along = self.b.two(Two::Add, along, root);
        let (x, y) = (self.b.two(Two::Mul, i, eta), self.b.two(Two::Mul, n, along));
        let v = self.b.two(Two::Sub, x, y);
        let none = self.b.two(Two::Less, k, zero);
        self.b.pick(v, zero, none)
    }

    fn fresnel(&mut self, a: &mut Args) -> Result<()> {
        let mut nums = [0; 3];
        for (o, v) in nums.iter_mut().zip(&a.vals) {
            *o = self.triple(v.clone())?;
        }
        let [i, n, eta] = nums;
        let d = self.b.dot(i, n);
        let c = self.b.one(One::Abs, d);
        let one = self.b.num(1.0);
        let inverse = self.b.two(Two::Div, one, eta);
        let (ee, cc) = (self.b.two(Two::Mul, inverse, inverse), self.b.two(Two::Mul, c, c));
        let g = self.b.two(Two::Add, ee, cc);
        let g = self.b.scale(g, 1.0, [-1.0; 3]);
        let zero = self.b.num(0.0);
        let some = self.b.two(Two::Less, zero, g);
        let g = self.b.one(One::Sqrt, g);
        let (up, down) = (self.b.two(Two::Add, g, c), self.b.two(Two::Sub, g, c));
        let side = self.b.two(Two::Div, down, up);
        let (x, y) = (self.b.two(Two::Mul, c, up), self.b.two(Two::Mul, c, down));
        let (x, y) = (self.b.scale(x, 1.0, [-1.0; 3]), self.b.scale(y, 1.0, [1.0; 3]));
        let f = self.b.two(Two::Div, x, y);
        let (ff, ss) = (self.b.two(Two::Mul, f, f), self.b.two(Two::Mul, side, side));
        let ff = self.b.scale(ff, 0.5, [0.5; 3]);
        let kr = self.b.two(Two::Mul, ff, ss);
        let kr = self.b.pick(one, kr, some);
        let kt = self.b.not(kr);
        let mut out = vec![(Ty::Float, kr), (Ty::Float, kt)];
        if a.vals.len() == 7 {
            out.push((VECTOR, self.mirrored(i, n)));
            out.push((VECTOR, self.refracted(i, n, eta)));
        }
        for (e, (ty, v)) in a.exprs[3..].iter().zip(out) {
            self.give(e, Val::Num(ty, v))?;
        }
        Ok(())
    }

    /// Writes what a function gives through one of its arguments.
    fn give(&mut self, to: &Expr, v: Val) -> Result<()> {
        match self.place(to)? {
            Some(p) => self.write(&p, v),
            None => self.fail(Why::Kind("=".into())),
        }
    }

    /// `p` turned around the way `axis` by `angle`.
    fn turned(&mut self, p: V, angle: V, axis: V) -> V {
        let axis = self.b.one(One::Unit, axis);
        let (s, c) = (self.b.one(One::Sin, angle), self.b.one(One::Cos, angle));
        let rest = self.b.not(c);
        let along = self.b.dot(axis, p);
        let along = self.b.two(Two::Mul, along, rest);
        let side = self.b.two(Two::Cross, axis, p);
        let (x, y, z) = (self.b.two(Two::Mul, p, c), self.b.two(Two::Mul, side, s), self.b.two(Two::Mul, axis, along));
        let v = self.b.two(Two::Add, x, y);
        self.b.two(Two::Add, v, z)
    }

    fn others(&mut self, mut a: Args, want: Option<Ty>) -> Result<Val> {
        let n = a.vals.len();
        match (a.name, n) {
            ("noise" | "snoise" | "cellnoise" | "hashnoise", _) => self.noise(a, want),
            ("spline", _) => self.spline(a),
            ("select", 3) => {
                let c = a.vals.pop().unwrap_or(Val::None);
                if let Val::Num(Ty::Triple(_), c) = c {
                    if !self.b.is_even(c) {
                        let (ty, [x, y]) = self.nums(&a)?;
                        let zero = self.b.num(0.0);
                        let same = self.b.two(Two::Same, c, zero);
                        let c = self.b.not(same);
                        return Ok(Val::Num(ty, self.blend(x, y, c)));
                    }
                }
                let c = self.truth(c)?;
                self.pick(&a.vals[0], &a.vals[1], c)
            }
            ("sincos", 3) => {
                let Val::Num(ty, x) = a.vals[0] else { return self.wrong(&a) };
                let (s, c) = (self.b.one(One::Sin, x), self.b.one(One::Cos, x));
                self.give(&a.exprs[1], Val::Num(ty, s))?;
                self.give(&a.exprs[2], Val::Num(ty, c))?;
                Ok(Val::None)
            }
            ("transform", 2 | 3) => self.transform(a),
            ("transformu", 3) => Ok(a.vals.remove(2)),
            ("transformc", 2 | 3) => {
                let v = a.vals.pop().unwrap_or(Val::None);
                let v = self.triple(v)?;
                let from = if n == 3 { self.text(&a, 0)? } else { "rgb".into() };
                let to = self.text(&a, n - 2)?;
                let Val::Num(_, v) = self.from_space(&from, v)? else { return self.wrong(&a) };
                self.to_space(&to, v)
            }
            ("transpose", 1) => match &a.vals[0] {
                Val::Mat(m) => Ok(Val::Mat(Rc::new(std::array::from_fn(|i| m[4 * (i % 4) + i / 4])))),
                _ => self.wrong(&a),
            },
            ("determinant", 1) => match &a.vals[0] {
                Val::Mat(m) => {
                    let m = m.clone();
                    Ok(Val::Num(Ty::Float, self.determinant(&m)))
                }
                _ => self.wrong(&a),
            },
            ("getmatrix", 2 | 3) => {
                for i in 0..n - 1 {
                    let s = self.text(&a, i)?;
                    self.space(&s)?;
                }
                let one = self.b.num(1.0);
                let whole = self.cast(Val::Num(Ty::Float, one), Ty::Matrix)?;
                self.give(&a.exprs[n - 1], whole)?;
                Ok(self.int(true))
            }
            ("arraylength", 1) => match &a.vals[0] {
                Val::List(_, l) => Ok(Val::Num(Ty::Int, self.b.num(l.len() as f32))),
                _ => self.wrong(&a),
            },
            ("raytype", 1) => {
                let camera = self.text(&a, 0)? == "camera";
                Ok(self.int(camera))
            }
            ("strlen", 1) => {
                let l = self.text(&a, 0)?.len();
                Ok(Val::Num(Ty::Int, self.b.num(l as f32)))
            }
            ("concat", _) => {
                let mut out = String::new();
                for i in 0..n {
                    out += &self.text(&a, i)?;
                    if out.len() > crate::parse::MAX_TEXT {
                        return self.fail(Why::Long);
                    }
                }
                Ok(Val::Str(out.into()))
            }
            ("backfacing", 0) | ("getattribute", _) => Ok(self.int(false)),
            _ if is_known(a.name) => self.wrong(&a),
            _ => self.fail(Why::Unknown(a.name.into())),
        }
    }

    fn text(&self, a: &Args, i: usize) -> Result<String> {
        match a.vals.get(i) {
            Some(Val::Str(s)) => Ok(s.to_string()),
            _ => self.wrong(a),
        }
    }

    /// The spaces that are one here, any other is refused.
    pub fn space(&self, name: &str) -> Result<()> {
        match name {
            "common" | "world" | "object" | "shader" | "" => Ok(()),
            _ => self.fail(Why::Unsupported(format!("\"{name}\""))),
        }
    }

    fn transform(&mut self, mut a: Args) -> Result<Val> {
        let p = a.vals.pop().unwrap_or(Val::None);
        let Val::Num(ty @ Ty::Triple(kind), v) = p else { return self.wrong(&a) };
        let m = match &a.vals[..] {
            [Val::Mat(m)] => m.clone(),
            spaces => {
                for s in spaces {
                    let Val::Str(s) = s else { return self.wrong(&a) };
                    self.space(s)?;
                }
                return Ok(Val::Num(ty, v));
            }
        };
        let rows: [V; 3] = std::array::from_fn(|i| self.b.join(m[4 * i], m[4 * i + 1], m[4 * i + 2]));
        if kind == Triple::Normal {
            // By the inverse turned over, so it stays upright on what is stretched.
            let up = [(1, 2), (2, 0), (0, 1)].map(|(i, k)| self.b.two(Two::Cross, rows[i], rows[k]));
            let size = self.b.dot(rows[0], up[0]);
            let v = self.by_rows(v, up);
            return Ok(Val::Num(ty, self.b.two(Two::Div, v, size)));
        }
        let mut out = self.by_rows(v, rows);
        if kind == Triple::Point {
            let by = self.b.join(m[12], m[13], m[14]);
            out = self.b.two(Two::Add, out, by);
            let last = self.b.join(m[3], m[7], m[11]);
            let w = self.b.dot(v, last);
            let w = self.b.two(Two::Add, w, m[15]);
            if self.b.known(w) != Some([1.0; 3]) {
                out = self.b.two(Two::Div, out, w);
            }
        }
        Ok(Val::Num(ty, out))
    }

    fn by_rows(&mut self, v: V, rows: [V; 3]) -> V {
        let mut out = [0; 3];
        for (i, o) in out.iter_mut().enumerate() {
            let [x, y, z] = rows.map(|r| self.b.part(r, i));
            let column = self.b.join(x, y, z);
            *o = self.b.dot(v, column);
        }
        self.b.join(out[0], out[1], out[2])
    }

    fn determinant(&mut self, m: &[V; 16]) -> V {
        let mut sum = self.b.num(0.0);
        for k in 0..4 {
            let rows: [V; 3] = std::array::from_fn(|r| {
                let at: Vec<V> = (0..4).filter(|c| *c != k).map(|c| m[4 * (r + 1) + c]).collect();
                self.b.join(at[0], at[1], at[2])
            });
            let c = self.b.two(Two::Cross, rows[1], rows[2]);
            let d = self.b.dot(rows[0], c);
            let d = self.b.two(Two::Mul, d, m[k]);
            sum = self.b.two(if k % 2 == 0 { Two::Add } else { Two::Sub }, sum, d);
        }
        sum
    }

    // Colors.

    /// A color whose three numbers are of the space `name`.
    pub fn from_space(&mut self, name: &str, v: V) -> Result<Val> {
        let v = match name {
            "rgb" | "RGB" | "linear" | "common" => v,
            "hsv" => {
                let [h, s, x] = [0, 1, 2].map(|i| self.b.part(v, i));
                let pure = self.hue(h);
                let one = self.b.num(1.0);
                let c = self.b.mix(one, pure, s);
                self.b.two(Two::Mul, c, x)
            }
            "hsl" => {
                let [h, s, l] = [0, 1, 2].map(|i| self.b.part(v, i));
                let pure = self.hue(h);
                let far = self.b.scale(l, 2.0, [-1.0; 3]);
                let far = self.b.one(One::Abs, far);
                let far = self.b.not(far);
                let wide = self.b.two(Two::Mul, far, s);
                let off = self.b.scale(pure, 1.0, [-0.5; 3]);
                let off = self.b.two(Two::Mul, off, wide);
                self.b.two(Two::Add, off, l)
            }
            _ => return self.fail(Why::Unsupported(format!("\"{name}\""))),
        };
        Ok(Val::Num(COLOR, v))
    }

    fn to_space(&mut self, name: &str, v: V) -> Result<Val> {
        if matches!(name, "rgb" | "RGB" | "linear" | "common") {
            return Ok(Val::Num(COLOR, v));
        }
        if !matches!(name, "hsv" | "hsl") {
            return self.fail(Why::Unsupported(format!("\"{name}\"")));
        }
        let [r, g, b] = [0, 1, 2].map(|i| self.b.part(v, i));
        let (hi, lo) = (self.b.two(Two::Max, r, g), self.b.two(Two::Min, r, g));
        let (hi, lo) = (self.b.two(Two::Max, hi, b), self.b.two(Two::Min, lo, b));
        let wide = self.b.two(Two::Sub, hi, lo);
        let mut part = |x: V, y: V, by: f32| {
            let d = self.b.two(Two::Sub, x, y);
            let d = self.b.two(Two::Div, d, wide);
            self.b.scale(d, 1.0, [by; 3])
        };
        let (of_r, of_g, of_b) = (part(g, b, 0.0), part(b, r, 2.0), part(r, g, 4.0));
        let (is_r, is_g) = (self.b.two(Two::Same, r, hi), self.b.two(Two::Same, g, hi));
        let h = self.b.pick(of_b, of_g, is_g);
        let h = self.b.pick(h, of_r, is_r);
        let h = self.b.scale(h, 1.0 / 6.0, [0.0; 3]);
        let one = self.b.num(1.0);
        let h = self.b.two(Two::Mod, h, one);
        let v = if name == "hsv" {
            let s = self.b.two(Two::Div, wide, hi);
            self.b.join(h, s, hi)
        } else {
            let sum = self.b.two(Two::Add, hi, lo);
            let far = self.b.scale(sum, 1.0, [-1.0; 3]);
            let far = self.b.one(One::Abs, far);
            let far = self.b.not(far);
            let s = self.b.two(Two::Div, wide, far);
            let l = self.b.scale(sum, 0.5, [0.0; 3]);
            self.b.join(h, s, l)
        };
        Ok(Val::Num(COLOR, v))
    }

    /// The full color at a place on the wheel.
    fn hue(&mut self, h: V) -> V {
        let at = self.b.scale(h, 1.0, [1.0, 2.0 / 3.0, 1.0 / 3.0]);
        let one = self.b.num(1.0);
        let at = self.b.two(Two::Mod, at, one);
        let at = self.b.scale(at, 6.0, [-3.0; 3]);
        let at = self.b.one(One::Abs, at);
        let at = self.b.scale(at, 1.0, [-1.0; 3]);
        self.b.one(One::Hold, at)
    }

    // Patterns.

    fn noise(&mut self, mut a: Args, want: Option<Ty>) -> Result<Val> {
        let mut kind = a.name.to_string();
        if matches!(a.vals.first(), Some(Val::Str(_))) {
            kind = self.text(&a, 0)?;
            a.vals.remove(0);
        }
        let zero = self.b.num(0.0);
        let mut place = [zero; 4];
        let mut used = 0;
        for v in &a.vals {
            let Val::Num(ty, v) = v else { return self.wrong(&a) };
            if matches!(ty, Ty::Triple(_)) {
                if used != 0 {
                    return self.wrong(&a);
                }
                place[..3].copy_from_slice(&[0, 1, 2].map(|i| self.b.part(*v, i)));
                used = 3;
            } else {
                if used == 4 {
                    return self.wrong(&a);
                }
                place[used] = *v;
                used += 1;
            }
        }
        if used == 0 {
            return self.wrong(&a);
        }
        let [x, y, z, w] = place;
        let at = self.b.join(x, y, z);
        let ty = match want {
            Some(t @ Ty::Triple(_)) => t,
            _ => Ty::Float,
        };
        let three = ty != Ty::Float;
        let signed = matches!(&*kind, "snoise" | "perlin" | "simplex");
        let v = match &*kind {
            "noise" | "uperlin" | "usimplex" | "snoise" | "perlin" | "simplex" => {
                let w = (used == 4).then_some(w);
                let mut one = |i: usize| {
                    let at = self.b.scale(at, 1.0, APART[i]);
                    self.b.noise(at, w)
                };
                let v = if three {
                    let (x, y, z) = (one(0), one(1), one(2));
                    self.b.join(x, y, z)
                } else {
                    one(0)
                };
                if signed {
                    self.b.scale(v, 2.0, [-1.0; 3])
                } else {
                    v
                }
            }
            "cell" | "cellnoise" | "hash" | "hashnoise" => {
                let fine = kind.starts_with("hash");
                let (at, w) = if fine {
                    (self.b.scale(at, 4096.0, [0.0; 3]), self.b.scale(w, 4096.0, [0.0; 3]))
                } else {
                    (at, w)
                };
                let w = self.b.one(One::Floor, w);
                let far = self.b.konst([157.0, 113.0, 71.0]);
                let by = self.b.two(Two::Mul, far, w);
                let at = self.b.two(Two::Add, at, by);
                let v = self.b.hash(at);
                if three {
                    v
                } else {
                    self.b.part(v, 0)
                }
            }
            _ => return self.fail(Why::Unsupported(format!("\"{kind}\""))),
        };
        Ok(Val::Num(ty, v))
    }

    fn spline(&mut self, a: Args) -> Result<Val> {
        let name = self.text(&a, 0)?;
        let Some((rows, step)) = basis(&name) else {
            return self.fail(Why::Unsupported(format!("\"{name}\"")));
        };
        let Some(x) = a.vals.get(1).cloned() else { return self.wrong(&a) };
        let x = self.num(x)?;
        let knots: Vec<Val> = match &a.vals[2..] {
            [Val::List(_, l)] => l.to_vec(),
            [Val::Num(Ty::Int, n), Val::List(_, l)] => match self.b.known(*n) {
                Some([n, ..]) => l.iter().take(n.max(0.0) as usize).cloned().collect(),
                None => return self.fail(Why::Constant("spline".into())),
            },
            list => list.to_vec(),
        };
        if knots.len() < 4 {
            return self.wrong(&a);
        }
        let mut ty = Ty::Float;
        let mut ys = vec![];
        for k in &knots {
            let Val::Num(t, v) = k else { return self.wrong(&a) };
            ty = wider(ty, *t);
            ys.push(*v);
        }
        let pieces = (ys.len() - 4) / step + 1;
        let x = self.b.one(One::Hold, x);
        let x = self.b.scale(x, pieces as f32, [0.0; 3]);
        let whole = self.b.one(One::Floor, x);
        let last = self.b.num(pieces as f32 - 1.0);
        let whole = self.b.two(Two::Min, whole, last);
        let t = self.b.two(Two::Sub, x, whole);
        let used = |k: usize| rows.iter().any(|r| r[k] != 0.0);
        let mut near: [V; 4] = [ys[0], ys[1], ys[2], ys[3]];
        for i in 1..pieces {
            let at = self.b.num(i as f32 - 0.5);
            let past = self.b.two(Two::Less, at, whole);
            for (k, v) in near.iter_mut().enumerate().filter(|(k, _)| used(*k)) {
                *v = self.b.pick(*v, ys[i * step + k], past);
            }
        }
        let mut sum = self.b.num(0.0);
        for row in rows {
            sum = self.b.two(Two::Mul, sum, t);
            for (v, f) in near.iter().zip(row).filter(|(_, f)| *f != 0.0) {
                let v = self.b.scale(*v, f, [0.0; 3]);
                sum = self.b.two(Two::Add, sum, v);
            }
        }
        Ok(Val::Num(ty, sum))
    }
}

/// Whether the language itself has a function of that name.
pub fn is_known(name: &str) -> bool {
    const REST: &str = " abs fabs sign floor ceil round trunc sqrt sin cos tan radians degrees inversesqrt cbrt log \
         log2 log10 ln exp exp2 exp10 expm1 sinh cosh tanh asin acos atan atan2 pow mod fmod min max clamp mix step \
         aastep smoothstep linearstep isnan isinf isfinite filterwidth dot cross length normalize distance hypot \
         faceforward reflect refract fresnel luminance rotate noise snoise cellnoise hashnoise spline select sincos \
         transform transformu transformc transpose determinant getmatrix arraylength raytype strlen concat backfacing \
         getattribute isconnected printf fprintf warning error ";
    REST.contains(&format!(" {name} "))
        || CLOSURES.contains(&name)
        || TEXTURES.contains(&name)
        || REFUSED.contains(&name)
}
