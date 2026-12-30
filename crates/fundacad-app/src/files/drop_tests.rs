use std::path::PathBuf;

use super::{leftovers, plan, says, takes_any, Goes, Plan, Says};

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

fn planned(open: Option<&str>, imports: &[&str], environments: &[&str], skipped: &[&str], rejected: &[&str]) -> Plan {
    Plan {
        open: open.map(PathBuf::from),
        imports: paths(imports),
        environments: paths(environments),
        materials: vec![],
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
fn material_files_go_to_the_library_of_a_document() {
    let p = plan(&paths(&["E:/a/shop.fmat", "E:/a/Oak.FMAT"]));
    assert_eq!(p.materials, paths(&["E:/a/shop.fmat", "E:/a/Oak.FMAT"]));
    assert!(takes_any(&p));
    assert_eq!(leftovers(&p), None);

    let hint = |document, names: &[&str]| says(&paths(names), false, document, |_| Goes::New);
    let here = hint(true, &["E:/a/shop.fmat"]);
    assert_eq!(here.lines, [("material", "Adds the materials in shop.fmat".to_string())]);
    assert!(here.takes);
    let none = hint(false, &["E:/a/shop.fmat"]);
    assert!(!none.takes);
    assert_eq!(none.title, crate::i18n::t("files.openDocumentFirst"));
    assert_eq!(hint(false, &["E:/a/shop.fmat", "E:/a/lid.funda"]).lines.len(), 2);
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
                .child(layer(&t, None, move |p, _, _| got.borrow_mut().push(p.paths().to_vec())))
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

fn said(names: &[&str], waits: bool, goes: Goes) -> Says {
    says(&paths(names), waits, true, |_| goes)
}

fn hint(lines: &[(&'static str, &str)]) -> Says {
    let lines = lines.iter().map(|(i, l)| (*i, l.to_string())).collect();
    Says { title: "Drop to open or import".into(), lines, takes: true }
}

#[test]
fn the_hint_says_what_each_file_will_do() {
    let into = || Goes::Into("Bracket v3".into());
    assert_eq!(
        said(&["E:/a/one.funda", "E:/a/bolt.step", "E:/a/two.funda", "E:/a/sky.hdr", "E:/a/x.txt"], false, into()),
        hint(&[
            ("open", "Opens one.funda"),
            ("import", "Adds bolt.step to Bracket v3"),
            ("lightSun", "Lights the view with sky.hdr"),
            ("warning", "Leaves out 2 files"),
        ])
    );
    assert_eq!(said(&["a.stl", "b.dxf"], false, into()), hint(&[("import", "Adds 2 files to Bracket v3")]));
    assert_eq!(said(&["a.stl"], false, Goes::Ask), hint(&[("import", "Asks where a.stl goes")]));
    assert_eq!(said(&["a.stl"], false, Goes::New), hint(&[("import", "Starts a new document with a.stl")]));
    assert_eq!(
        said(&["day.hdr", "dusk.exr"], false, into()),
        hint(&[("lightSun", "Lights the view with dusk.exr"), ("warning", "Leaves out day.hdr")])
    );
}

#[test]
fn the_hint_names_a_file_it_cannot_read_and_says_when_a_drop_waits() {
    let unknown = |title: &str| Says { title: title.into(), lines: vec![], takes: false };
    assert_eq!(said(&["E:/a/x.txt"], false, Goes::New), unknown("FundaCAD cannot read x.txt"));
    assert_eq!(said(&["x.txt", "README"], true, Goes::New), unknown("FundaCAD cannot read these 2 files"));
    assert_eq!(
        said(&["a.stl"], true, Goes::Into("Lid".into())),
        hint(&[("import", "Adds a.stl to Lid"), ("history", "The files open once the current task is done.")])
    );
    assert_eq!(
        said(&["gears.fplugin", "b.fplugin", "x.txt"], true, Goes::New),
        hint(&[
            ("settings", "Shows the plugins gears.fplugin, b.fplugin in Preferences"),
            ("warning", "Leaves out x.txt")
        ])
    );
}

#[test]
fn without_a_document_a_panorama_lights_only_what_the_drop_brings() {
    let bare = |names: &[&str], waits| says(&paths(names), waits, false, |_| Goes::New);
    let needs = "Open a FundaCAD document first.";
    let alone = |lines: &[(&'static str, &str)]| Says { takes: false, title: needs.into(), ..hint(lines) };
    assert_eq!(bare(&["E:/sky/dusk.hdr"], false), alone(&[]));
    assert_eq!(bare(&["dusk.hdr", "x.txt"], false), alone(&[("warning", "Leaves out x.txt")]));
    assert_eq!(
        bare(&["gears.fplugin", "dusk.hdr"], false),
        hint(&[("settings", "Shows the plugin gears.fplugin in Preferences"), ("warning", needs)])
    );
    assert_eq!(
        bare(&["a.stl", "dusk.hdr"], false),
        hint(&[("import", "Starts a new document with a.stl"), ("lightSun", "Lights the view with dusk.hdr")])
    );
    assert_eq!(
        bare(&["Lid.funda", "dusk.hdr"], false),
        hint(&[("open", "Opens Lid.funda"), ("lightSun", "Lights the view with dusk.hdr")])
    );
    assert_eq!(
        bare(&["dusk.hdr"], true),
        hint(&[
            ("lightSun", "Lights the view with dusk.hdr"),
            ("history", "The files open once the current task is done.")
        ])
    );
}
