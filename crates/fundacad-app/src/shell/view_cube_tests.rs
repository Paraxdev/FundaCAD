use glam::{Vec2, Vec3};

use super::{hit, layout, nub_dirs, rotation, Part, Side, SIZE};
use crate::viewport::Camera;

fn cam(yaw: f32, pitch: f32) -> Camera {
    Camera { yaw, pitch, ..Camera::default() }
}

#[test]
fn the_home_view_shows_front_right_and_top() {
    let cube = layout(rotation(&Camera::default()));
    let mut seen: Vec<Side> = cube.labels.iter().map(|l| l.0).collect();
    seen.sort_by_key(|s| s.command());
    assert_eq!(seen, vec![Side::Front, Side::Right, Side::Top]);
}

#[test]
fn looking_from_the_front_shows_front_whole_in_the_middle() {
    let cube = layout(rotation(&cam(-std::f32::consts::FRAC_PI_2, 0.)));
    let middle = Vec2::splat(SIZE / 2.);
    assert_eq!(hit(&cube, middle), Some(Part::Plate(Side::Front)));
    let (_, at, facing) = cube.labels.iter().find(|l| l.0 == Side::Front).copied().unwrap();
    assert!((at - middle).length() < 0.5 && facing > 0.99);
}

#[test]
fn a_corner_nub_turns_to_its_diagonal() {
    let c = Camera::default();
    let cube = layout(rotation(&c));
    let corner = c.eye() - c.target;
    let dir = Vec3::new(corner.x.signum(), corner.y.signum(), corner.z.signum());
    let rot = rotation(&c);
    let k = SIZE / (2. * 1.15);
    let p = rot * (dir * 0.5);
    let at = Vec2::new(SIZE / 2. + p.x * k, SIZE / 2. - p.y * k);
    assert_eq!(hit(&cube, at), Some(Part::Nub(dir.normalize())));
}

#[test]
fn the_box_corner_outside_the_cube_takes_no_click() {
    let cube = layout(rotation(&cam(-std::f32::consts::FRAC_PI_2, 0.)));
    assert_eq!(hit(&cube, Vec2::new(2., 2.)), None);
}

#[test]
fn twenty_nubs_twelve_edges_and_eight_corners() {
    let nubs = nub_dirs();
    assert_eq!(nubs.len(), 20);
    assert_eq!(nubs.iter().filter(|n| n.0.abs().min_element() == 0.).count(), 12);
}

fn menu(redefined: bool) -> Vec<(String, bool)> {
    let app = gpui::TestAppContext::single();
    let v = app.update(|cx| gpui::AppContext::new(cx, |_| crate::viewport::Viewport::new()));
    super::side_menu(Side::Top, redefined, v)
        .into_iter()
        .map(|row| match row {
            crate::overlay::MenuRow::Item(i) => (i.label.to_string(), i.disabled),
            _ => panic!("only item rows"),
        })
        .collect()
}

#[test]
fn a_face_menu_sets_the_side_from_a_face_and_resets_only_a_redefined_side() {
    let plain = menu(false);
    assert_eq!(plain.len(), 2);
    assert!(plain[0].0.contains("TOP") && !plain[0].1);
    assert!(plain[1].1, "a side at its default has nothing to reset");
    let redefined = menu(true);
    assert_eq!(redefined[0], plain[0]);
    assert_eq!(redefined[1], (plain[1].0.clone(), false));
}

#[test]
fn a_german_cube_reads_vorne_and_a_long_word_fits_its_plate() {
    crate::i18n::speak("de");
    assert_eq!(Side::Front.label(), "VORNE");
    crate::i18n::speak("es");
    let word = Side::Back.label();
    assert_eq!(word, "POSTERIOR");
    let mut app = crate::shell::test_app::with_real_letters();
    let window = app.add_window(|_, _| gpui::Empty);
    let straight = super::label_room(rotation(&cam(-std::f32::consts::FRAC_PI_2, 0.)), Side::Front);
    let turned = super::label_room(rotation(&Camera::default()), Side::Right);
    assert!(turned < straight && turned > straight / 2., "{turned} {straight}");
    let sizes = [("TOP", straight), (word.as_str(), straight), ("RECHTS", turned)];
    let [short, long, side] =
        window.update(&mut app, |_, w, _| sizes.map(|(word, room)| super::label_size(word, 1., room, w))).unwrap();
    assert_eq!(short, 11.);
    assert!((5. ..9.).contains(&long), "{long}");
    assert!((6. ..10.).contains(&side), "{side}");
}
