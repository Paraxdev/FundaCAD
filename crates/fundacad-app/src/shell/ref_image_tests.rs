use super::opacity_at;
use crate::refimage::MIN_OPACITY;
use gpui::TestAppContext;

#[test]
fn the_slider_maps_its_track_to_the_opacity_range() {
    assert_eq!(opacity_at(10., 10., 100.), MIN_OPACITY);
    assert_eq!(opacity_at(110., 10., 100.), 1.);
    assert_eq!(opacity_at(-50., 10., 100.), MIN_OPACITY);
    assert_eq!(opacity_at(500., 10., 100.), 1.);
    let mid = opacity_at(60., 10., 100.);
    assert!((mid - (MIN_OPACITY + 1.) / 2.).abs() < 1e-6);
}

#[gpui::test]
fn a_pending_image_insert_stops_at_a_live_replacement(app: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = crate::shell::test_app::open(app, None) else { return };
    let dir = cx.update(|_, cx| viewport.read(cx).blob_dir().unwrap().to_path_buf());
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bracket.jpg");
    std::fs::write(&path, crate::refimage::tests::photo(6)).unwrap();
    let insert = |window: &mut gpui::Window, cx: &mut gpui::App| {
        super::insert(viewport.downgrade(), Some(path.clone()), window, cx);
    };
    cx.update(|window, cx| {
        insert(window, cx);
        viewport.update(cx, |v, cx| {
            let replace = |d: &mut fundacad_client::Doc| {
                d.insert("parameters".into(), serde_json::json!({"width": 17.5}));
                Ok(())
            };
            v.replace_doc("lid", "Open".into(), replace, cx).unwrap().unwrap();
        });
    });
    cx.run_until_parked();
    let names = |cx: &gpui::App| viewport.read(cx).ref_images().into_iter().map(|r| r.name).collect::<Vec<_>>();
    assert!(cx.update(|_, cx| names(cx)).is_empty());
    cx.update(insert);
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| names(cx)), ["bracket.jpg"]);
    std::fs::remove_file(path).unwrap();
}
