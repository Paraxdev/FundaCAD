use std::path::PathBuf;

use super::{leftovers, plan, takes_any, Plan};

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

fn planned(open: Option<&str>, imports: &[&str], environments: &[&str], skipped: &[&str], rejected: &[&str]) -> Plan {
    Plan {
        open: open.map(PathBuf::from),
        imports: paths(imports),
        environments: paths(environments),
        skipped: paths(skipped),
        rejected: paths(rejected),
    }
}

#[test]
fn nothing_dropped_opens_nothing_and_says_nothing() {
    let p = plan(&[]);
    assert_eq!(p, planned(None, &[], &[], &[], &[]));
    assert!(!takes_any(&p));
    assert_eq!(leftovers(&p), None);
}

#[test]
fn one_document_opens() {
    for name in ["D:/w/Lid v2.funda", "D:/w/arm.FUNDAB", "C:/old/part.neocad"] {
        let p = plan(&paths(&[name]));
        assert_eq!(p, planned(Some(name), &[], &[], &[], &[]), "{name}");
        assert_eq!(leftovers(&p), None);
    }
}

#[test]
fn mesh_and_cad_files_import_in_drop_order() {
    let p = plan(&paths(&["C:/scan/part.stl", "F:/m/bracket.STEP", "F:/m/a.3mf", "F:/m/b.step.gz", "F:/m/c.igs"]));
    assert_eq!(
        p,
        planned(
            None,
            &["C:/scan/part.stl", "F:/m/bracket.STEP", "F:/m/a.3mf", "F:/m/b.step.gz", "F:/m/c.igs"],
            &[],
            &[],
            &[]
        )
    );
    assert!(takes_any(&p));
    assert_eq!(leftovers(&p), None);
}

#[test]
fn panoramas_light_the_view_and_the_last_one_wins() {
    let p = plan(&paths(&["E:/sky/noon.hdr", "E:/sky/dusk.EXR"]));
    assert_eq!(p, planned(None, &[], &["E:/sky/noon.hdr", "E:/sky/dusk.EXR"], &[], &[]));
    assert_eq!(p.environments.last(), Some(&PathBuf::from("E:/sky/dusk.EXR")));
}

#[test]
fn a_mixed_drop_opens_the_first_document_and_imports_the_rest() {
    let p = plan(&paths(&[
        "E:/a/notes.txt",
        "E:/a/bolt.step",
        "E:/a/one.funda",
        "E:/a/sky.hdr",
        "E:/a/two.fundab",
        "E:/a/README",
        "E:/a/nut.obj",
    ]));
    assert_eq!(
        p,
        planned(
            Some("E:/a/one.funda"),
            &["E:/a/bolt.step", "E:/a/nut.obj"],
            &["E:/a/sky.hdr"],
            &["E:/a/two.fundab"],
            &["E:/a/notes.txt", "E:/a/README"],
        )
    );
    assert_eq!(
        leftovers(&p).as_deref(),
        Some(
            "Not imported, FundaCAD cannot read notes.txt, README. Only one document opens at a time, so two.fundab \
             stayed closed."
        )
    );
}

#[test]
fn only_unreadable_files_take_nothing() {
    let p = plan(&paths(&["F:/m/notes.txt", "F:/m/funda", "F:/m/dot."]));
    assert_eq!(p.rejected.len(), 3);
    assert!(!takes_any(&p));
    assert_eq!(leftovers(&p).as_deref(), Some("Nothing was imported, FundaCAD cannot read notes.txt, funda, dot.."));
}

mod window {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use gpui::{
        div, point, px, Context, ExternalPaths, FileDropEvent, InteractiveElement as _, IntoElement,
        ParentElement as _, Render, Styled as _, TestAppContext, Window,
    };

    use super::super::layer;

    type Got = Rc<RefCell<Vec<Vec<PathBuf>>>>;

    struct Bench(Got);

    impl Render for Bench {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = crate::theme::state(cx).theme().clone();
            let got = self.0.clone();
            div()
                .size_full()
                .child(div().id("panel").absolute().left(px(40.)).top(px(30.)).w(px(220.)).h(px(310.)).occlude())
                .child(layer(&t, move |p, _, _| got.borrow_mut().push(p.paths().to_vec())))
        }
    }

    fn drop_at(x: f32, y: f32, names: &[&str]) -> Vec<Vec<PathBuf>> {
        let mut app = TestAppContext::single();
        app.update(|cx| crate::theme::init(crate::theme::Settings::default(), vec![], cx));
        let got = Got::default();
        let bench = got.clone();
        let (_view, cx) = app.add_window_view(move |_, _| Bench(bench));
        cx.run_until_parked();
        let position = point(px(x), px(y));
        let paths = ExternalPaths(names.iter().map(PathBuf::from).collect());
        cx.simulate_event(FileDropEvent::Entered { position, paths });
        cx.simulate_event(FileDropEvent::Pending { position });
        cx.simulate_event(FileDropEvent::Submit { position });
        got.take()
    }

    #[test]
    fn a_drop_over_a_panel_that_occludes_is_taken() {
        assert_eq!(drop_at(97., 141., &["D:/w/lid.funda", "D:/w/a.txt"]), [paths(&["D:/w/lid.funda", "D:/w/a.txt"])]);
    }

    #[test]
    fn a_drop_beside_the_panels_is_taken() {
        assert_eq!(drop_at(415., 87., &["C:/scan/part.stl"]), [paths(&["C:/scan/part.stl"])]);
    }

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }
}

#[test]
fn a_file_url_names_its_path_and_other_urls_name_none() {
    use super::file_url_path;
    assert_eq!(file_url_path("file:///Users/me/Lid%20v2.fundacad"), Some(PathBuf::from("/Users/me/Lid v2.fundacad")));
    assert_eq!(file_url_path("file://localhost/tmp/a.funda"), Some(PathBuf::from("/tmp/a.funda")));
    assert_eq!(file_url_path("file:///tmp/%C3%A9t%C3%A9.funda"), Some(PathBuf::from("/tmp/\u{e9}t\u{e9}.funda")));
    assert_eq!(file_url_path("file:///tmp/100%.funda"), Some(PathBuf::from("/tmp/100%.funda")));
    assert_eq!(file_url_path("https://fundacad.dev/a.funda"), None);
    assert_eq!(file_url_path("file://"), None);
}

#[test]
fn the_long_document_name_opens_like_a_funda() {
    let p = plan(&paths(&["D:/w/bracket.fundacad", "D:/w/BRACKET.FUNDACAD"]));
    assert_eq!(p.open, Some(PathBuf::from("D:/w/bracket.fundacad")));
    assert_eq!(p.skipped, paths(&["D:/w/BRACKET.FUNDACAD"]));
}
