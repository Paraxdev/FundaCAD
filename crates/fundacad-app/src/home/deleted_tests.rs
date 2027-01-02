use std::fs;
use std::path::PathBuf;

use super::deleted::{list, restore, sweep, take, KEEP_DAYS};
use super::keys_tests::{home, settle};
use crate::shell::test_app::wait;

const DAY: u64 = 86_400_000;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-deleted-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("work")).unwrap();
    dir
}

#[test]
fn a_deleted_document_comes_back_whole_and_never_over_another() {
    let dir = temp("back");
    let (bin, doc) = (dir.join("deleted"), dir.join("work/Lid.funda.json"));
    fs::write(&doc, "first").unwrap();
    let first = take(&bin, &doc, Some(5), 1000).unwrap();
    assert!(!doc.exists());
    fs::write(&doc, "second").unwrap();
    let second = take(&bin, &doc, None, 1000).unwrap();
    assert_eq!(list(&bin), [first.clone(), second.clone()]);
    fs::write(&doc, "third").unwrap();

    assert_eq!(restore(&first, None).unwrap(), dir.join("work/Lid (2).funda.json"));
    fs::remove_dir_all(dir.join("work")).unwrap();
    assert_eq!(restore(&second, None).unwrap(), doc, "its folder is made again");
    assert_eq!(fs::read_to_string(&doc).unwrap(), "second");
    assert!(list(&bin).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_document_that_cannot_go_back_or_be_taken_stays_where_it_is() {
    let dir = temp("stays");
    let (bin, doc) = (dir.join("deleted"), dir.join("work/Lid.funda"));
    fs::write(&doc, "lid").unwrap();
    // A file stands where the folder of the list should be made.
    let blocked = dir.join("blocked");
    fs::write(&blocked, "").unwrap();
    assert!(take(&blocked, &doc, None, 1).is_err());
    assert_eq!(fs::read_to_string(&doc).unwrap(), "lid");
    assert!(take(&bin, &dir.join("work/Gone.funda"), None, 1).is_err());
    assert!(list(&bin).is_empty());

    // The same for its own folder, as with a drive that is no longer there.
    let gone = take(&bin, &doc, None, 1).unwrap();
    fs::remove_dir_all(dir.join("work")).unwrap();
    fs::write(dir.join("work"), "").unwrap();
    assert!(restore(&gone, None).is_err());
    assert_eq!(list(&bin), [gone.clone()]);
    let other = dir.join("documents");
    assert_eq!(restore(&gone, Some(&other)).unwrap(), other.join("Lid.funda"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_month_later_it_is_gone_and_a_damaged_note_loses_nothing() {
    let dir = temp("month");
    let (bin, doc) = (dir.join("deleted"), dir.join("work/Lid.funda"));
    for at in [DAY, 2 * DAY] {
        fs::write(&doc, "lid").unwrap();
        take(&bin, &doc, None, at).unwrap();
    }
    sweep(&bin, KEEP_DAYS * DAY + DAY);
    let left = list(&bin);
    assert_eq!(left.iter().map(|d| d.deleted_at).collect::<Vec<_>>(), [2 * DAY]);
    fs::write(left[0].file.with_file_name("from.json"), "{").unwrap();
    let left = list(&bin);
    assert_eq!((left[0].file.is_file(), &left[0].from.path), (true, &None));
    assert_eq!(restore(&left[0], Some(&dir)).unwrap(), dir.join("Lid.funda"));
    let _ = fs::remove_dir_all(&dir);
}

#[gpui::test]
fn home_deletes_a_document_lists_it_and_puts_it_back(app: &mut gpui::TestAppContext) {
    let dir = temp("home");
    crate::settings::use_config_in(&dir.join("config"));
    let Some((_, _, lid, bracket, cx)) = home(app, "deleted-home") else { return };
    let click = |cx: &mut gpui::VisualTestContext, id: &'static str| {
        let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("no {id}")).center();
        cx.simulate_click(at, gpui::Modifiers::default());
        settle(cx);
    };
    let recents = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| crate::files::recent::list(cx).into_iter().map(|r| r.path).collect::<Vec<_>>())
    };
    assert!(cx.debug_bounds("home-nav-deleted").is_none(), "nothing to list yet");
    cx.update(|_, cx| super::deleted_view::delete(lid.clone(), "Lid".into(), cx));
    wait("the file to go", cx, |_| !lid.exists());
    settle(cx);
    assert_eq!(recents(cx), [bracket.clone()]);
    click(cx, "home-nav-deleted");
    assert!(cx.debug_bounds("home-deleted-0").is_some() && cx.debug_bounds("home-deleted-1").is_none());
    click(cx, "home-restore-0");
    wait("the file to come back", cx, |_| lid.exists());
    settle(cx);
    assert_eq!(recents(cx), [bracket, lid.clone()], "in its old place");
    assert!(cx.debug_bounds("home-deleted-0").is_none());

    // The document on screen stays.
    cx.update(|window, cx| super::open_path(lid.clone(), window, cx));
    settle(cx);
    wait("the document", cx, |cx| crate::files::current(cx).is_some_and(|f| f.read(cx).is_at(&lid)));
    cx.update(|_, cx| super::deleted_view::delete(lid.clone(), "Lid".into(), cx));
    settle(cx);
    assert!(lid.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_under_the_name_of_a_document_is_never_taken_or_cleaned_up() {
    let dir = temp("folder");
    let (bin, at) = (dir.join("deleted"), dir.join("work/Part.funda"));
    fs::create_dir_all(at.join("photos")).unwrap();
    fs::write(at.join("photos/one.jpg"), "one").unwrap();
    assert!(take(&bin, &at, None, 1).is_err());
    assert!(at.join("photos/one.jpg").is_file());
    assert!(fs::read_dir(&bin).map_or(true, |mut d| d.next().is_none()));

    // What an app before this one took.
    let held = bin.join("1-0");
    fs::create_dir_all(&held).unwrap();
    fs::rename(&at, held.join("Part.funda")).unwrap();
    fs::write(held.join("from.json"), "{}").unwrap();
    sweep(&bin, 1 + KEEP_DAYS * DAY);
    assert!(held.join("Part.funda/photos/one.jpg").is_file());
    let _ = fs::remove_dir_all(&dir);
}
