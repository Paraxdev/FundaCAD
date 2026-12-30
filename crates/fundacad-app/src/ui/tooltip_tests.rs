use std::path::Path;

// Viewport, prefs and the material dock belong to other work and keep their own tooltips for now.
const SKIP: [&str; 4] = ["ui", "viewport", "prefs", "materials.rs"];

fn direct_tips(src: &str) -> usize {
    src.matches("Tooltip::new(").count()
}

fn walk(dir: &Path, hits: &mut Vec<(String, usize)>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if SKIP.contains(&name.as_str()) {
            continue;
        }
        if p.is_dir() {
            walk(&p, hits);
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
            let n = direct_tips(&std::fs::read_to_string(&p).unwrap());
            if n > 0 {
                hits.push((p.display().to_string(), n));
            }
        }
    }
}

#[test]
fn counts_tooltips_built_in_place() {
    let src = ".tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)) .tooltip(text(a)) \
               .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new(\"b\").build(w, cx))";
    assert_eq!(direct_tips(src), 2);
    assert_eq!(direct_tips(".tooltip(crate::ui::tooltip::text(tip)).tooltip(tooltip::text(\"Grid\"))"), 0);
}

#[test]
fn screens_build_tooltips_through_the_shared_helper() {
    let mut hits = vec![];
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut hits);
    hits.sort();
    assert_eq!(hits, Vec::<(String, usize)>::new(), "use crate::ui::tooltip::text, it fades the tip in");
}

/// The box of `hint` over a target the pointer rests on, and the pointer.
fn hover(hint: &'static str) -> (gpui::Bounds<gpui::Pixels>, gpui::Point<gpui::Pixels>) {
    use gpui::*;
    struct Hinted(&'static str);
    impl Render for Hinted {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(div().id("hinted").size(px(100.)).tooltip(super::text(self.0)))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
    });
    let (_, cx) = app.add_window_view(|_, _| Hinted(hint));
    let at = point(px(40.), px(40.));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (cx.debug_bounds("tooltip-box").expect("the hint is drawn"), at)
}

#[test]
fn a_hint_opens_clear_of_the_pointer() {
    let (tip, at) = hover("Hide");
    assert!(tip.left() >= at.x + gpui::px(12.) && tip.top() >= at.y + gpui::px(12.), "{tip:?}");
}

#[test]
fn a_long_hint_wraps() {
    let (short, _) = hover("Hide");
    let (long, _) = hover("Inside is the enclosed side, or the side a line bends toward. Two sides puts Thickness inside and Thickness 2 outside");
    assert!(long.size.width <= gpui::px(super::MAX_W) && long.size.height > short.size.height * 1.5, "{long:?}");
}
