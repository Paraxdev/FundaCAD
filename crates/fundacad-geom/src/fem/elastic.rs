//! Linear elastic materials for the solver. Stresses are [xx, yy, zz, xy, yz, zx] throughout, shear strains the
//! engineering ones.

use std::fmt;

type V3 = [f64; 3];
type M6 = [[f64; 6]; 6];

/// The two axes each stress component acts on.
const PAIRS: [[usize; 2]; 6] = [[0, 0], [1, 1], [2, 2], [0, 1], [1, 2], [2, 0]];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Material {
    /// Young's modulus in MPa and Poisson's ratio.
    Isotropic {
        e: f64,
        nu: f64,
    },
    Orthotropic(Orthotropic),
}

/// Three planes of symmetry along `frame`, an orthonormal set of axes. `nu` and `g` belong to the pairs 12, 23 and
/// 31, and nu 12 is the shrink along 2 for a pull along 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orthotropic {
    pub e: V3,
    pub nu: V3,
    pub g: V3,
    pub frame: [V3; 3],
}

impl Material {
    /// Layers stacked along `normal`, a unit vector: alike in every direction of the layer, and across the layers
    /// only `across` times as stiff.
    pub fn layered(e: f64, nu: f64, across: f64, normal: V3) -> Material {
        let g = e / (2.0 * (1.0 + nu));
        Material::Orthotropic(Orthotropic {
            e: [e, e, across * e],
            nu: [nu, nu, across * nu],
            g: [g, across * g, across * g],
            frame: frame_of(normal),
        })
    }

    /// The stiffest direction's Young's modulus.
    pub fn stiffest(&self) -> f64 {
        match self {
            Material::Isotropic { e, .. } => *e,
            Material::Orthotropic(o) => o.e.into_iter().fold(0.0, f64::max),
        }
    }

    /// None for constants no real solid has.
    pub(super) fn law(&self) -> Option<Law> {
        match self {
            &Material::Isotropic { e, nu } => {
                let real = e.is_finite() && e > 0.0 && nu.is_finite() && nu > -1.0 && nu < 0.5;
                real.then(|| Law::Lame(lame(e, nu)))
            }
            Material::Orthotropic(o) => o.law().map(|l| Law::Full(Box::new(l))),
        }
    }
}

impl fmt::Display for Material {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Material::Isotropic { e, nu } => write!(
                f,
                "the material needs a Young's modulus above 0 and a Poisson's ratio between -1 and 0.5, got E = {e} MPa and nu = {nu}"
            ),
            Material::Orthotropic(o) => write!(
                f,
                "no solid has these stiffnesses in its three directions, got E = {:?} MPa, nu = {:?} and G = {:?} MPa",
                o.e, o.nu, o.g
            ),
        }
    }
}

/// Lame's constants (lambda, mu).
pub(super) fn lame(e: f64, nu: f64) -> (f64, f64) {
    let mu = e / (2.0 * (1.0 + nu));
    let lambda = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
    (lambda, mu)
}

/// An orthonormal right-handed set whose third axis is `normal`.
fn frame_of(normal: V3) -> [V3; 3] {
    let small = (0..3).min_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs())).unwrap_or(0);
    let mut seed = [0.0; 3];
    seed[small] = 1.0;
    let first = cross(seed, normal);
    let len = dot(first, first).sqrt();
    let first = first.map(|c| c / len);
    [first, cross(normal, first), normal]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Stress from strain, in the form the material allows. Isotropic keeps Lame's two constants, which give the bits
/// the solver always gave.
pub(super) enum Law {
    Lame((f64, f64)),
    Full(Box<Full>),
}

pub(super) struct Full {
    /// Stiffness along the model's axes.
    c: M6,
    /// Compliance along the model's axes.
    s: M6,
}

impl Orthotropic {
    fn law(&self) -> Option<Full> {
        let [e1, e2, e3] = self.e;
        let numbers = [self.e, self.nu, self.g].concat();
        if !numbers.iter().all(|x| x.is_finite()) || self.e.iter().chain(&self.g).any(|&x| x <= 0.0) {
            return None;
        }
        for i in 0..3 {
            for j in 0..3 {
                let want = if i == j { 1.0 } else { 0.0 };
                // A NaN axis has to fail too.
                if !((dot(self.frame[i], self.frame[j]) - want).abs() <= 1e-6) {
                    return None;
                }
            }
        }
        let (s12, s23, s31) = (-self.nu[0] / e1, -self.nu[1] / e2, -self.nu[2] / e3);
        let s = [[1.0 / e1, s12, s31], [s12, 1.0 / e2, s23], [s31, s23, 1.0 / e3]];
        let minor = |a: usize, b: usize| s[a][a] * s[b][b] - s[a][b] * s[a][b];
        let cofactors = [cross(s[1], s[2]), cross(s[2], s[0]), cross(s[0], s[1])];
        let det = dot(s[0], cofactors[0]);
        // Straining it any way has to take work, or the system has no solution.
        if [minor(0, 1), minor(1, 2), minor(2, 0), det].iter().any(|&m| m.is_nan() || m <= 0.0) {
            return None;
        }
        let (mut c_own, mut s_own) = ([[0.0; 6]; 6], [[0.0; 6]; 6]);
        for i in 0..3 {
            for j in 0..3 {
                s_own[i][j] = s[i][j];
                c_own[i][j] = cofactors[i][j] / det;
            }
            s_own[3 + i][3 + i] = 1.0 / self.g[i];
            c_own[3 + i][3 + i] = self.g[i];
        }
        let f = &self.frame;
        // `stress` takes a stress from the frame to the model's axes, `strain` an engineering strain.
        let (mut stress, mut strain) = ([[0.0; 6]; 6], [[0.0; 6]; 6]);
        for (row, &[i, j]) in PAIRS.iter().enumerate() {
            for (col, &[a, b]) in PAIRS.iter().enumerate() {
                let one = f[a][i] * f[b][j];
                let both = one + f[b][i] * f[a][j];
                stress[row][col] = if a == b { one } else { both };
                strain[row][col] = if i == j { one } else { both };
            }
        }
        Some(Full { c: turned(&stress, &c_own), s: turned(&strain, &s_own) })
    }
}

/// t m t^T.
fn turned(t: &M6, m: &M6) -> M6 {
    let mut out = [[0.0; 6]; 6];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, slot) in row.iter_mut().enumerate() {
            for (a, line) in m.iter().enumerate() {
                for (b, x) in line.iter().enumerate() {
                    *slot += t[i][a] * x * t[j][b];
                }
            }
        }
    }
    out
}

impl Full {
    /// Adds `w` times the stiffness between the nodes of shape gradients `ga` and `gb`.
    pub(super) fn couple(&self, ga: V3, gb: V3, w: f64) -> [V3; 3] {
        let (a, b) = (strains(ga), strains(gb));
        let mut out = [[0.0; 3]; 3];
        for (i, row) in out.iter_mut().enumerate() {
            for (j, slot) in row.iter_mut().enumerate() {
                for (p, line) in self.c.iter().enumerate() {
                    if a[p][i] != 0.0 {
                        for (q, c) in line.iter().enumerate() {
                            *slot += w * a[p][i] * c * b[q][j];
                        }
                    }
                }
            }
        }
        out
    }

    /// The stress of a displacement gradient h[i][j] = du_j / dx_i.
    pub(super) fn stress(&self, h: &[V3; 3]) -> [f64; 6] {
        let strain = PAIRS.map(|[i, j]| if i == j { h[i][i] } else { h[i][j] + h[j][i] });
        [0, 1, 2, 3, 4, 5].map(|p| self.c[p].iter().zip(&strain).map(|(c, e)| c * e).sum())
    }

    /// d : C^-1 : d for a stress d.
    pub(super) fn complementary(&self, d: &[f64; 6]) -> f64 {
        (0..6).map(|p| d[p] * self.s[p].iter().zip(d).map(|(s, x)| s * x).sum::<f64>()).sum()
    }
}

/// The strain each unit displacement of a node of shape gradient `g` makes.
fn strains(g: V3) -> [V3; 6] {
    [[g[0], 0.0, 0.0], [0.0, g[1], 0.0], [0.0, 0.0, g[2]], [g[1], g[0], 0.0], [0.0, g[2], g[1]], [g[2], 0.0, g[0]]]
}

/// The pull across a plane of unit normal `n` and the shear along it.
pub fn across(s: &[f64; 6], n: V3) -> (f64, f64) {
    let [xx, yy, zz, xy, yz, zx] = *s;
    let t = [xx * n[0] + xy * n[1] + zx * n[2], xy * n[0] + yy * n[1] + yz * n[2], zx * n[0] + yz * n[1] + zz * n[2]];
    let pull = dot(t, n);
    (pull, (dot(t, t) - pull * pull).max(0.0).sqrt())
}

/// The largest principal stress, the hardest pull in any direction.
pub fn hardest_pull(s: &[f64; 6]) -> f64 {
    let [xx, yy, zz, xy, yz, zx] = *s;
    let mean = (xx + yy + zz) / 3.0;
    let (a, b, c) = (xx - mean, yy - mean, zz - mean);
    let j2 = 0.5 * (a * a + b * b + c * c) + xy * xy + yz * yz + zx * zx;
    if j2 <= 0.0 {
        return mean;
    }
    let j3 = a * (b * c - yz * yz) - xy * (xy * c - yz * zx) + zx * (xy * yz - b * zx);
    let r = (j2 / 3.0).sqrt();
    let angle = (j3 / (2.0 * r * r * r)).clamp(-1.0, 1.0).acos() / 3.0;
    mean + 2.0 * r * angle.cos()
}
