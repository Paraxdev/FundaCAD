pub type P3 = [f64; 3];

pub fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn mix(a: P3, b: P3, t: f64) -> P3 {
    add(scale(a, 1.0 - t), scale(b, t))
}

pub fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn length(a: P3) -> f64 {
    dot(a, a).sqrt()
}

pub fn distance(a: P3, b: P3) -> f64 {
    length(sub(a, b))
}

/// Zero stays zero.
pub fn unit(a: P3) -> P3 {
    let l = length(a);
    if l > 1e-300 {
        scale(a, 1.0 / l)
    } else {
        [0.0; 3]
    }
}

pub fn centroid(points: impl IntoIterator<Item = P3>) -> P3 {
    let (sum, n) = points.into_iter().fold(([0.0; 3], 0usize), |(s, n), p| (add(s, p), n + 1));
    scale(sum, 1.0 / n.max(1) as f64)
}
