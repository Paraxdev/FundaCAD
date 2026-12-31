use glam::Vec2;

use super::*;

const ROOT: Vec2 = Vec2::new(100.0, 100.0);

fn reach(pieces: &[Piece], dir: Vec2) -> (f32, f32) {
    let along = pieces.iter().flat_map(|p| &p.pts).map(|p| (*p - ROOT).dot(dir));
    along.fold((f32::MAX, f32::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)))
}

#[test]
fn an_arrow_has_one_head_at_its_tip() {
    assert_eq!(ARROW[ARROW.len() - 1], (0.0, feel::SHORT_ARROW));
    let wide: Vec<f32> = ARROW.iter().filter(|(r, _)| *r > 3.0).map(|(_, y)| *y).collect();
    assert!(wide.iter().all(|y| *y > 25.0), "{wide:?}");
}

#[test]
fn every_handle_is_drawn_where_it_is_grabbed() {
    let grips = [HandleKind::Pull, HandleKind::Blend(None), HandleKind::Round, HandleKind::Slide, HandleKind::End];
    for grip in grips {
        for scale in [1.0, 0.45] {
            let tip = ROOT + Vec2::X * feel::SHORT_ARROW * scale;
            for p in pieces(grip, ROOT, tip, scale) {
                for at in p.pts {
                    let off = super::super::parts::push_reach(ROOT, tip, at, scale);
                    assert!(off <= 0.0, "{grip:?} at {scale}: {at} is {off} outside");
                }
            }
        }
    }
}

#[test]
fn the_light_stays_at_the_upper_left_whichever_way_the_handle_points() {
    for i in 0..12 {
        let dir = Vec2::from_angle(i as f32 / 12.0 * std::f32::consts::TAU + 0.1);
        let all = pieces(HandleKind::Pull, ROOT, ROOT + dir * feel::SHORT_ARROW, 1.0);
        let middle = |tone: Tone| {
            let pts = &all.iter().find(|p| p.tone == tone).unwrap().pts;
            pts.iter().copied().sum::<Vec2>() / pts.len() as f32
        };
        assert!((middle(Tone::Lit) - middle(Tone::Shade)).dot(LIGHT) > 0.0, "{dir}");
    }
}

#[test]
fn the_edge_handle_says_whether_it_rounds_or_cuts() {
    let (fillet, chamfer) = (corner(Some(Treatment::Fillet)), corner(Some(Treatment::Chamfer)));
    assert_eq!((corner(None).len(), chamfer.len()), (3, 4));
    assert!(fillet.len() > 8);
    assert_eq!((fillet[0], fillet[fillet.len() - 1]), (chamfer[0], chamfer[3]));
}

#[test]
fn a_handle_seen_along_its_way_or_small_stays_a_plain_knob() {
    let marks = |tip: Vec2, scale: f32| {
        pieces(HandleKind::Blend(None), ROOT, tip, scale).iter().filter(|p| p.stroke.is_some()).count()
    };
    assert_eq!((marks(ROOT + Vec2::X * 45.0, 1.0), marks(ROOT + Vec2::X * 20.0, 0.45)), (1, 0));
    let (lo, hi) = reach(&pieces(HandleKind::Pull, ROOT, ROOT, 1.0), Vec2::X);
    assert!(lo < -4.0 && hi > 4.0);
}
