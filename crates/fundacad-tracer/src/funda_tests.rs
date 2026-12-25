use super::*;

#[test]
fn a_normals_axis_survives_half_floats() {
    for (v, h) in [(0.0, 0x0000), (1.0, 0x3c00), (-1.0, 0xbc00), (0.5, 0x3800), (-0.25, 0xb400), (1.5, 0x3c00)] {
        assert_eq!(to_half(v), h, "{v}");
    }
    let mut last = -2.0;
    for i in -4000..=4000 {
        let v = i as f32 / 4000.0;
        let back = from_half(to_half(v));
        assert!((back - v).abs() <= 1.0 / 4096.0, "{v} came back as {back}");
        assert!(back >= last, "{v} came back as {back}, below {last}");
        last = back;
    }
    // Either side of the step from the subnormal halves to the normal ones.
    for v in [1.0 / 16384.0, 0.999_99 / 16384.0, 0.5 / 16384.0] {
        assert!((from_half(to_half(v)) - v).abs() <= 1.0 / 16_777_216.0, "{v}");
    }
}
