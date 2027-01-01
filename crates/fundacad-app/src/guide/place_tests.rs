use gpui::{point, px, size, Bounds, Pixels, Size};

use super::*;

const VIEW: Size<Pixels> = Size { width: px(1280.), height: px(800.) };
const BUBBLE: Size<Pixels> = Size { width: px(280.), height: px(140.) };

fn at(x: f32, y: f32, w: f32, h: f32) -> Box {
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}

#[test]
fn it_stands_beside_the_control_and_moves_off_an_open_menu() {
    let tile = at(8., 300., 40., 40.);
    let mut keep = Keep::default();
    let free = bubble(tile, VIEW, BUBBLE, &keep).unwrap();
    assert!(free.left() > tile.right(), "{free:?}");
    keep.menus.push(at(60., 200., 260., 400.));
    let moved = bubble(tile, VIEW, BUBBLE, &keep).unwrap();
    assert!(!moved.intersects(&keep.menus[0]) && !moved.intersects(&ring(tile)), "{moved:?}");
}

#[test]
fn it_hides_while_every_place_is_under_a_menu_but_covers_a_dialog_when_it_must() {
    let tile = at(600., 380., 40., 40.);
    let all = at(0., 0., 1280., 800.);
    assert_eq!(bubble(tile, VIEW, BUBBLE, &Keep { menus: vec![all], ..Keep::default() }), None);
    assert!(bubble(tile, VIEW, BUBBLE, &Keep { avoid: vec![all], ..Keep::default() }).is_some());
}

#[test]
fn a_caption_alone_keeps_off_the_open_sketch() {
    let sketch = at(400., 60., 500., 600.);
    let keep = Keep { work: Some(sketch), ..Keep::default() };
    let b = caption(VIEW, BUBBLE, &keep).unwrap();
    assert!(!b.intersects(&sketch), "{b:?}");
    let phone = size(px(390.), px(844.));
    let b = caption(phone, BUBBLE, &Keep::default()).unwrap();
    assert!(b.left() >= px(16.) && b.right() <= px(374.), "{b:?}");
}
