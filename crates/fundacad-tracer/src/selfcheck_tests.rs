use super::*;

const N: usize = (W * H) as usize;

/// The reference of a flat scene of linear light `v`, and its picture.
fn flat(v: f32) -> (Reference, Vec<u8>) {
    let shown = display16([v; 3])[0] as f32 / 257.0;
    (Reference { rgb: vec![shown; N * 3] }, [[shown.round() as u8; 3].as_slice(), &[255]].concat().repeat(N))
}

fn judged(picture: &[u8], light: &[V]) -> SelfCheck {
    judge(picture, light, light, &flat(0.5).0)
}

#[test]
fn a_right_picture_has_no_wrong_step() {
    let c = judged(&flat(0.5).1, &[[0.5; 3]; N]);
    assert!(c.passed && !c.black, "{c:?}");
    assert_eq!((c.wrong, c.nan, c.step), (0.0, 0, None));
}

#[test]
fn a_wrong_picture_says_how_much_is_off_and_which_step() {
    let right = flat(0.5).1;
    let c = judged(&vec![0; N * 4], &[[0.0; 3]; N]);
    assert_eq!((c.passed, c.black, c.wrong, c.drawn, c.step), (false, true, 1.0, 0.0, Some("the light")));

    // The lower half is black and one of its pixels is no number.
    let mut half = right.clone();
    half[N * 2..].fill(0);
    let mut light = [[0.5; 3]; N];
    light[N / 2..].fill([0.0; 3]);
    light[N - 1] = [f32::NAN; 3];
    let c = judged(&half, &light);
    assert_eq!((c.passed, c.black, c.wrong, c.nan, c.step), (false, false, 0.5, 1, Some("the light")));
    assert!((c.drawn * 2.0 - c.expected).abs() < 1.0, "{c:?}");
    let line = c.report();
    assert!(line.contains("50 % of the picture is wrong, not all black, 1 pixels are not a number"), "{line}");
    assert!(!line.contains('\n'));

    let c = judged(&half, &[[0.5; 3]; N]);
    assert_eq!((c.passed, c.step), (false, Some("the tone mapping")));
}

#[test]
fn first_hits_off_the_ball_and_the_floor_are_counted() {
    let normals = golden_hits();
    let (ball, floor) = (normals[(H / 2 * W + W / 2) as usize].0, normals[N - 1].0);
    assert!(dot(ball, ball) > 0.99 && ball != floor);
    assert_eq!(floor, [0.0, 0.0, 1.0]);
    let guides = |f: &dyn Fn(V) -> V| -> Vec<[f32; 4]> {
        normals
            .iter()
            .flat_map(|&(n, z)| {
                let [x, y, w] = f(n);
                [[0., 0., 0., z], [x, y, w, 1.], [0.; 4]]
            })
            .collect()
    };
    assert_eq!(hits_off(&guides(&|n| n)), 0.0);
    for scale in [0., 0.5, f32::NAN, 1.02] {
        let mut measured = guides(&|n| n);
        for pixel in measured.chunks_exact_mut(3) {
            pixel[0][3] *= scale;
        }
        assert_eq!(hits_off(&measured) > HITS_OFF, scale != 1.02);
    }
    assert_eq!(hits_off(&[]), 1.0);
    assert!(hits_off(&guides(&|_| [0.0; 3])) > 0.5, "nothing was hit");
    assert_eq!(hits_off(&guides(&|_| [f32::NAN; 3])), 1.0);
}
