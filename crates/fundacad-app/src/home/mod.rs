//! Home: New and Open, the recent documents and the examples, over the stage while the title bar stays live.

#[cfg(test)]
mod background_tests;
#[cfg(test)]
mod deleted_tests;
#[cfg(test)]
mod folders_tests;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
mod list_tests;
#[cfg(test)]
#[path = "recent_examples_tests.rs"]
mod tests;
#[cfg(test)]
mod thumbs_tests;
#[cfg(test)]
mod welcome_tests;

#[cfg(test)]
#[path = "versions_tests.rs"]
mod versions_tests;

pub mod background;
pub mod deleted;
mod deleted_view;
mod drawer;
pub mod folders;
pub mod list;
pub mod thumbs;
pub mod versions;
pub mod welcome;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fundacad_client::Doc;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};

use background::Background;
use list::{Entry, Sort};

use crate::files::dialog::file_dialog;
use crate::files::recent;
use crate::i18n::{self, t, tr, Label};
use crate::motion::{hover_bg, mix, Transition};
use crate::shell::modal::button;
use crate::shell::regions::{self, Region};
use crate::theme::{
    Mode, Rgb, Theme, FLOAT_GAP, FLOAT_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, FS_TITLE, R_LG, R_PILL, S_0, S_1, S_2, S_3,
    S_4, S_5, W_SEMIBOLD,
};
use crate::ui::controls::CHECK_R;
use crate::ui::{compact, follow_language, icon, icon_button, reach, solid_card, text};

const SIDE_W: f32 = 220.;
const CARD_W: f32 = 200.;
const CARD_MIN: f32 = 160.;
const NEW_W: f32 = 90.;
const NEW_H: f32 = 108.;
const LOGO_H: f32 = 30.;
/// The lockup-home SVGs carry this natural height, see the titlebar note on SVG size.
const LOGO_W: f32 = 640. * LOGO_H / 124.;

pub struct Example {
    pub id: &'static str,
    /// Its lines are `home.example.{key}.name`, `.caption` and `.hint`.
    pub key: &'static str,
    pub icon: &'static str,
    /// The document it starts, None while the example is only a placeholder.
    pub text: Option<&'static str>,
}

macro_rules! template {
    ($id:literal) => {
        Some(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/templates/", $id, ".funda")))
    };
}

/// Home's cards in the order of examples/templates/examples.json, with the 3D printer after them.
pub const EXAMPLES: &[Example] = &[
    Example { id: "wall-bracket", key: "wallBracket", icon: "stress", text: template!("wall-bracket") },
    Example { id: "box-with-lid", key: "boxWithLid", icon: "shell", text: template!("box-with-lid") },
    Example { id: "capsule-holder", key: "capsuleHolder", icon: "thread", text: template!("capsule-holder") },
    Example { id: "plate", key: "plate", icon: "box", text: template!("plate") },
    Example { id: "pinned-lever", key: "pinnedLever", icon: "rotate", text: template!("pinned-lever") },
    // Placeholder: the person picked an open printer design whose license allows shipping it, the STEP is not in yet.
    Example { id: "printer", key: "printer", icon: "assembly", text: None },
];

impl Example {
    pub fn line(&self, part: &str) -> String {
        t(&format!("home.example.{}.{part}", self.key))
    }
}

pub fn example_doc(example: &Example) -> Option<Doc> {
    serde_json::from_str(example.text?).ok()
}

actions!(home, [FocusSearch, Back]);

pub(crate) const CONTEXT: &str = "Home";

struct State {
    shown: bool,
    focus: FocusHandle,
    /// Home was just shown and takes the keyboard on its next frame.
    claim: bool,
    /// Made on the first frame Home shows and dropped when it closes, so each opening starts with an empty search.
    search: Option<(Entity<InputState>, Subscription)>,
    /// The language the search field's placeholder reads in.
    search_language: String,
    sort: Sort,
    /// The folder shown, None for the recent files.
    folder: Option<PathBuf>,
    deleted: Vec<deleted::Deleted>,
    /// The deleted documents are shown in place of a folder.
    bin: bool,
    /// Each folder's last listing, Err for one that could not be read. A folder not in here is still being read.
    listings: HashMap<PathBuf, Result<folders::Listing, ()>>,
    /// The search field was drawn on the last frame.
    searchable: bool,
    welcome_hidden: bool,
    /// The What's new card is up this run.
    news: bool,
    news_timer: Option<Task<()>>,
    pictures: thumbs::Shown<Arc<Image>>,
    drawer: Option<drawer::Drawer>,
    /// The document whose drawer just closed, its Versions button takes the keys at the next draw.
    drawer_closed: Option<PathBuf>,
    /// Files that failed to open this run, badged on their cards.
    unreadable: HashSet<PathBuf>,
    // Check case variants once per visit. Opening a card checks the actual file again.
    aliases: HashMap<(PathBuf, PathBuf), bool>,
    /// Follows the card Tab reaches.
    scroll: ScrollHandle,
}

impl Global for State {}

pub fn init(cx: &mut App, shown: bool) {
    let focus = cx.focus_handle();
    let sort = Sort::parse(crate::settings::read::<String>(list::SORT_KEY).as_deref());
    let returning = !recent::list(cx).is_empty();
    let news = welcome::decide(returning, welcome::seen().as_deref(), welcome::VERSION, !welcome::NOTES.is_empty());
    if news == welcome::News::Record {
        welcome::mark_seen();
    }
    cx.set_global(State {
        shown,
        focus,
        claim: shown,
        search: None,
        search_language: String::new(),
        sort,
        folder: None,
        deleted: Vec::new(),
        bin: false,
        listings: HashMap::new(),
        searchable: false,
        welcome_hidden: welcome::closed(),
        news: news == welcome::News::Show,
        news_timer: None,
        pictures: Default::default(),
        drawer: None,
        drawer_closed: None,
        unreadable: HashSet::new(),
        aliases: HashMap::new(),
        scroll: ScrollHandle::new(),
    });
    deleted_view::refresh(cx);
    // Home's own context is deeper than the workspace's, so these win over Find and the Cancel command.
    cx.bind_keys([
        KeyBinding::new(crate::primary!("f"), FocusSearch, Some(CONTEXT)),
        KeyBinding::new("escape", Back, Some(CONTEXT)),
    ]);
    crate::commands::register(cx, "home", Label::Key("home.title"), crate::commands::Group::View, |_, cx| {
        set(cx, !is_shown(cx))
    });
    #[cfg(feature = "shot")]
    drawer::register_shots(cx);
}

pub fn is_shown(cx: &App) -> bool {
    cx.try_global::<State>().is_some_and(|s| s.shown)
}

/// What takes the keys when the focused control goes away, None while Home is closed.
pub fn focus(cx: &App) -> Option<FocusHandle> {
    cx.try_global::<State>().filter(|s| s.shown).map(|s| s.focus.clone())
}

/// The folder Home shows, None while Home is closed or shows the recent files.
pub fn shown_folder(cx: &App) -> Option<PathBuf> {
    cx.try_global::<State>().filter(|s| s.shown).and_then(|s| s.folder.clone())
}

/// Marks a file that failed to open, or clears the mark once it opens.
pub fn mark_unreadable(cx: &mut App, path: &Path, unreadable: bool) {
    if !cx.has_global::<State>() {
        return;
    }
    let state = cx.global_mut::<State>();
    if unreadable {
        state.unreadable.insert(path.to_path_buf());
    } else {
        state.unreadable.remove(path);
    }
}

/// FundaCAD 1's card badge: the document on screen, a file gone from disk, or one that failed to open.
pub fn badge(open: bool, missing: bool, unreadable: bool) -> Option<&'static str> {
    if open {
        Some("home.card.open")
    } else if missing {
        Some("home.card.missing")
    } else if unreadable {
        Some("home.card.unreadable")
    } else {
        None
    }
}

/// The card's time line, the last save first as FundaCAD 1 shows it.
pub fn card_when(now: u64, opened_at: Option<u64>, edited_at: Option<u64>) -> String {
    match (edited_at, opened_at) {
        (Some(at), _) => edited_line(now, at),
        (None, Some(at)) => opened_line(now, at),
        (None, None) => String::new(),
    }
}

pub fn set(cx: &mut App, shown: bool) {
    if cx.has_global::<State>() {
        let s = cx.global_mut::<State>();
        s.claim = shown && !s.shown;
        s.shown = shown;
        if !shown {
            s.aliases.clear();
            s.search = None;
            s.folder = None;
            s.bin = false;
            s.news_timer = None;
            s.drawer = None;
            s.drawer_closed = None;
        }
    }
    cx.refresh_windows();
}

fn search_input(window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let state = cx.global::<State>();
    if let Some((input, _)) = &state.search {
        let (input, shown) = (input.clone(), state.search_language.clone());
        if let Some(now) = follow_language(&input, &shown, "home.search", window, cx) {
            cx.global_mut::<State>().search_language = now;
        }
        return input;
    }
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(i18n::t("home.search")));
    let sub = window.subscribe(&input, cx, |_, e: &InputEvent, window, cx| match e {
        InputEvent::Change => cx.refresh_windows(),
        InputEvent::PressEnter { .. } => open_first_match(window, cx),
        _ => {}
    });
    let state = cx.global_mut::<State>();
    state.search = Some((input.clone(), sub));
    state.search_language = i18n::language();
    input
}

/// The documents of the folder shown, or the recent ones, and the sort they are drawn in.
fn documents(cx: &App) -> (Vec<Entry>, Sort) {
    let state = cx.global::<State>();
    if state.bin {
        return (deleted_view::entries(cx), state.sort);
    }
    let recents = recent::list(cx);
    match state.folder.as_ref().map(|d| state.listings.get(d)) {
        None => {
            let stat = |p: &Path| std::fs::metadata(p).ok().as_ref().and_then(list::mtime_ms);
            (list::recent_entries(&recents, stat), state.sort)
        }
        Some(Some(Ok(l))) => (folders::folder_entries(&l.files, &recents), state.sort.in_folder()),
        Some(_) => (Vec::new(), state.sort.in_folder()),
    }
}

/// Enter in the search box: the first document card, or the first example when no document matches.
fn open_first_match(window: &mut Window, cx: &mut App) {
    let query = query(cx);
    let state = cx.global::<State>();
    if state.drawer.is_some() || state.bin || query.trim().is_empty() {
        return;
    }
    let (all, sort) = documents(cx);
    if let Some(e) = list::sort(list::filter(all, &query), sort).into_iter().next() {
        return open_path(e.path, window, cx);
    }
    if let Some(doc) = matching_examples(&query).into_iter().find_map(|i| example_doc(&EXAMPLES[i])) {
        start_example(doc, window, cx);
    }
}

fn query(cx: &App) -> String {
    cx.global::<State>().search.as_ref().map(|(i, _)| i.read(cx).value().to_string()).unwrap_or_default()
}

fn focus_search(window: &mut Window, cx: &mut App) {
    if !cx.global::<State>().searchable {
        return;
    }
    if let Some((input, _)) = cx.global::<State>().search.as_ref().map(|(i, _)| (i.clone(), ())) {
        input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.select_all(window, cx);
        });
    }
}

/// Escape clears the search first, a second press closes Home.
fn back(window: &mut Window, cx: &mut App) {
    if cx.global::<State>().drawer.is_some() {
        return drawer::close(window, cx);
    }
    let input = cx.global::<State>().search.as_ref().map(|(i, _)| i.clone());
    match input {
        Some(input) if !input.read(cx).value().is_empty() => {
            input.update(cx, |s, cx| s.set_value("", window, cx));
            cx.refresh_windows();
        }
        _ => set(cx, false),
    }
}

fn set_sort(cx: &mut App, sort: Sort) {
    cx.global_mut::<State>().sort = sort;
    crate::settings::write(list::SORT_KEY, &sort.id());
    cx.refresh_windows();
}

/// Shows a folder's documents, read again each time, or the recent files for None.
fn show_folder(cx: &mut App, folder: Option<PathBuf>) {
    let state = cx.global_mut::<State>();
    (state.folder, state.bin) = (folder.clone(), false);
    cx.refresh_windows();
    let Some(dir) = folder else { return };
    cx.spawn(async move |cx| {
        let read = dir.clone();
        let listing = cx.background_spawn(async move { folders::list_folder(&read).map_err(|_| ()) }).await;
        cx.update(|cx| {
            cx.global_mut::<State>().listings.insert(dir, listing);
            cx.refresh_windows();
        });
    })
    .detach();
}

fn show_deleted(cx: &mut App) {
    let state = cx.global_mut::<State>();
    (state.folder, state.bin) = (None, true);
    cx.refresh_windows();
    deleted_view::refresh(cx);
}

fn add_folder(window: &mut Window, cx: &mut App) {
    let dialog = file_dialog(window).set_title(i18n::t("home.nav.addFolderTitle"));
    cx.spawn(async move |cx| {
        let Some(picked) = dialog.pick_folder().await else { return };
        let dir = picked.path().to_path_buf();
        cx.update(|cx| {
            folders::add(&dir, now());
            if let Some(saved) = folders::get().into_iter().find(|f| folders::same_path(&f.path, &dir)) {
                show_folder(cx, Some(saved.path));
            }
        });
    })
    .detach();
}

fn remove_folder(cx: &mut App, dir: &Path) {
    folders::remove(dir);
    let s = cx.global_mut::<State>();
    s.listings.remove(dir);
    if s.folder.as_deref() == Some(dir) {
        s.folder = None;
    }
    cx.refresh_windows();
}

/// A picture was stored for `path`, its card reads it again.
pub fn picture_stored(cx: &mut App, path: &Path) {
    if cx.has_global::<State>() {
        cx.global_mut::<State>().pictures.stored(path);
        cx.refresh_windows();
    }
}

/// The cards' pictures as far as they are read, reading the missing ones off the UI thread.
fn pictures(entries: &[Entry], cx: &mut App) -> Vec<Option<Arc<Image>>> {
    let s = cx.global_mut::<State>();
    let (shown, wanted, generation) =
        s.pictures.want(entries.iter().map(|e| (e.path.as_path(), e.edited_at, e.missing)));
    if !wanted.is_empty() {
        cx.spawn(async move |cx| {
            let read = cx
                .background_spawn(async move {
                    let dir = thumbs::dir();
                    wanted
                        .into_iter()
                        .map(|(path, at)| {
                            let jpeg = thumbs::picture_of(dir.as_deref(), &path);
                            let pic = jpeg.map(|b| Arc::new(Image::from_bytes(ImageFormat::Jpeg, b)));
                            (path, at, pic)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            cx.update(|cx| {
                cx.global_mut::<State>().pictures.landed(generation, read);
                cx.refresh_windows();
            });
        })
        .detach();
    }
    shown
}

/// A start from a double clicked file closes Home within a moment, which does not count as reading the card.
fn time_news(cx: &mut App) {
    let s = cx.global::<State>();
    if !s.news || s.news_timer.is_some() {
        return;
    }
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
        welcome::mark_seen();
    });
    cx.global_mut::<State>().news_timer = Some(task);
}

fn hide_news(cx: &mut App) {
    welcome::mark_seen();
    cx.global_mut::<State>().news = false;
    cx.refresh_windows();
}

fn sort_label(sort: Sort) -> String {
    i18n::t(&format!("home.sort.{}", sort.id()))
}

/// When a recent file was opened, in words, from milliseconds since the Unix epoch.
pub fn opened_line(now: u64, at: u64) -> String {
    let (kind, when) = ago(now, at);
    tr!("home.card.opened", kind = kind, when = when)
}

/// When a file was last saved, in words.
pub fn edited_line(now: u64, at: u64) -> String {
    let (kind, when) = ago(now, at);
    tr!("home.card.edited", kind = kind, when = when)
}

/// How long ago, or the date once it is a week back.
pub fn when(now: u64, at: u64) -> String {
    ago(now, at).1
}

fn ago(now: u64, at: u64) -> (&'static str, String) {
    const MIN: u64 = 60_000;
    const HOUR: u64 = 60 * MIN;
    const DAY: u64 = 24 * HOUR;
    let when = match now.saturating_sub(at) {
        a if a < MIN => t("time.ago.now"),
        a if a < HOUR => tr!("time.ago.minutes", n = a / MIN),
        a if a < DAY => tr!("time.ago.hours", n = a / HOUR),
        a if a < 2 * DAY => t("time.ago.yesterday"),
        a if a < 7 * DAY => tr!("time.ago.days", n = a / DAY),
        _ => return ("date", date(at)),
    };
    ("ago", when)
}

/// A UTC date as "12 Nov 2026".
fn date(ms: u64) -> String {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    // Howard Hinnant's days to civil date.
    let z = (ms / 86_400_000) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    tr!("date.short", day = day.to_string(), month = MONTHS[(month - 1) as usize], year = year.to_string())
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn start_example(doc: Doc, window: &mut Window, cx: &mut App) {
    if let Some(files) = crate::files::current(cx) {
        crate::files::new_from(files, doc, window, cx);
    }
}

fn run(id: &'static str) -> impl Fn(&ClickEvent, &mut Window, &mut App) {
    move |_, window, cx| crate::commands::run(id, window, cx)
}

/// Home over the stage, None while it is closed.
pub fn view(t: &Theme, window: &mut Window, cx: &mut App) -> Option<Stateful<Div>> {
    if !is_shown(cx) {
        return None;
    }
    let search = search_input(window, cx);
    let state = cx.global::<State>();
    let focus = state.focus.clone();
    let scroll_handle = state.scroll.clone();
    time_news(cx);
    let state = cx.global::<State>();
    let (news, welcome_hidden) = (state.news, state.welcome_hidden);
    let (folder, bin, deleted) = (state.folder.clone(), state.bin, state.deleted.clone());
    let nav = Nav { folder: folder.as_deref(), bin: (bin || !deleted.is_empty()).then_some(bin) };
    let listing = folder.as_ref().map(|d| state.listings.get(d).cloned());
    let query = query(cx);
    let saved = folders::get();
    let (all, shown_sort) = documents(cx);
    let has_docs = !all.is_empty();
    let fresh = folder.is_none() && !bin && !has_docs;
    let compact = compact::on();
    let edge = px(inset());
    let searchable = shows_tools(has_docs, !saved.is_empty());
    let state = cx.global_mut::<State>();
    state.searchable = searchable;
    let claim = std::mem::take(&mut state.claim);
    let drawer_focus = state.drawer.as_ref().map(|d| d.focus.clone());
    let drawer_claim = state.drawer.as_mut().is_some_and(|d| std::mem::take(&mut d.claim));
    let drawer_closed = state.drawer_closed.take().filter(|_| focus.is_focused(window));
    let search_focused = search.focus_handle(cx).is_focused(window);
    if let Some(drawer) = drawer_focus.as_ref().filter(|_| drawer_claim) {
        window.focus(drawer, cx);
    } else if searchable && claim {
        search.update(cx, |s, cx| s.focus(window, cx));
        // A keyboard with keys searches at once, the on screen one waits for a tap.
        window.dismiss_virtual_keyboard();
    } else if !searchable && (claim || search_focused) {
        window.focus(&focus, cx);
    }
    let entries = list::filter(all, &query);
    let entries = if bin { entries } else { list::sort(entries, shown_sort) };
    let now = now();
    let in_folder = folder.is_some();

    let mut scroll = div()
        .id("home-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .track_scroll(&scroll_handle)
        .when(compact && (!saved.is_empty() || nav.bin.is_some()), |d| d.child(places(t, &saved, nav)))
        .when(news, |d| d.child(news_card(t)))
        .when(fresh && query.is_empty() && !welcome_hidden, |d| d.child(welcome_block(t)));
    let shown_examples = matching_examples(&query);
    let guided = matches_name(&i18n::current(), "home.firstBracket.name", &query);
    let any_example = guided || !shown_examples.is_empty();
    if bin {
        let pics = pictures(&entries, cx);
        let tiles = entries.iter().zip(pics).enumerate().filter_map(|(i, (e, pic))| {
            let of = deleted.iter().find(|d| d.file == e.path)?;
            Some(deleted_view::tile(t, i, e, of.clone(), pic, now))
        });
        let empty = match has_docs {
            true => i18n::t("home.empty.noMatch"),
            false => i18n::t("home.deleted.none"),
        };
        scroll = match entries.is_empty() {
            true => scroll.child(empty_line(t, empty)),
            false => scroll.child(deleted_view::note(t)).child(grid().children(tiles)),
        };
    } else if fresh {
        if any_example {
            scroll = scroll.child(section(t, i18n::t("home.startHere"))).child(examples(t, guided, &shown_examples));
        }
    } else {
        if !entries.is_empty() {
            let pics = pictures(&entries, cx);
            let here = crate::files::current(cx).and_then(|f| f.read(cx).path().map(Path::to_path_buf));
            let unreadable = cx.global::<State>().unreadable.clone();
            let cards = entries.iter().zip(pics).enumerate().map(|(i, (e, pic))| {
                let open = here.as_deref().is_some_and(|path| {
                    if path == e.path {
                        return true;
                    }
                    if !cfg!(windows) || !folders::same_path(path, &e.path) {
                        return false;
                    }
                    *cx.global_mut::<State>()
                        .aliases
                        .entry((path.to_owned(), e.path.clone()))
                        .or_insert_with(|| crate::files::same_document(path, &e.path))
                });
                let b = badge(open, e.missing, unreadable.contains(&e.path));
                let place = CardPlace { in_folder, badge: b, keys: drawer_closed.as_ref() == Some(&e.path) };
                doc_card(t, i, e, pic, now, place)
            });
            scroll = scroll.child(grid().children(cards));
        } else if has_docs {
            if !any_example {
                scroll = scroll.child(empty_line(t, i18n::t("home.empty.noMatch")));
            }
        } else if let (Some(dir), Some(l)) = (&folder, &listing) {
            let line = match l {
                Some(Err(())) => tr!("home.empty.folderUnreadable", folder = folders::folder_name(dir)),
                Some(Ok(_)) => i18n::t("home.empty.folder"),
                None => i18n::t("home.empty.looking"),
            };
            scroll = scroll.child(empty_line(t, line));
        }
        if any_example {
            scroll = scroll.child(section(t, i18n::t("home.examples"))).child(examples(t, guided, &shown_examples));
        }
    }
    if compact {
        scroll = scroll.child(foot(t));
    }
    let truncated = matches!(&listing, Some(Some(Ok(l))) if l.truncated);

    // The drawer covers Home's close, and with no blur behind it a second X would show through beside its own.
    let drawer_open = cx.global::<State>().drawer.is_some();
    let main = div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(S_4))
                .px(edge)
                .pt(px(S_5))
                .pb(px(S_3))
                .when(compact, |d| d.gap(px(S_2)).pt(px(S_2)).pb(px(S_1)))
                .child(new_strip(t))
                .child(div().flex_1())
                .when(!drawer_open, |d| {
                    d.child(reach::reached(
                        "home-close",
                        icon_button(t, "home-close", "close", 28., 15., t.text_dim).on_click(|_, _, cx| set(cx, false)),
                    ))
                }),
        )
        .when(searchable, |d| d.child(tools(t, &search, (!bin).then_some(shown_sort), in_folder)))
        .when(truncated, |d| d.child(empty_line(t, tr!("home.folder.truncated", n = folders::MAX_LISTED)).py(px(S_1))))
        .child(reach::pane(&scroll_handle, scroll))
        .when(!compact, |d| d.child(foot(t)));

    let mut context = regions::context(Region::Home);
    context.add(CONTEXT);
    let ring = regions::held(Region::Home, &focus, window, cx);
    context.add(reach::OWNS_TAB);
    let tab_root = drawer_focus.unwrap_or_else(|| focus.clone());
    // The open drawer covers these, so Tab does not walk what it hides.
    let reachable = |child: Div| match drawer_open {
        true => child.into_any_element(),
        false => reach::dialog(&focus, child).into_any_element(),
    };
    Some(
        div()
            .id("home")
            .absolute()
            .size_full()
            .track_focus(&focus)
            .key_context(context)
            .on_action(|_: &FocusSearch, window, cx| focus_search(window, cx))
            .on_action(|_: &Back, window, cx| back(window, cx))
            // Home covers the document, whose edits would change unseen.
            .on_action(|a: &crate::commands::Run, _, cx| {
                if !matches!(a.0.as_ref(), "undo" | "redo") {
                    cx.propagate();
                }
            })
            .on_key_down(move |e, window, cx| {
                if let Some(back) = reach::tab(e) {
                    cx.stop_propagation();
                    reach::step(Some(&tab_root), back, window, cx);
                }
            })
            .occlude()
            .flex()
            .child(backdrop(t))
            .when(!compact, |d| d.child(reachable(side(t, &saved, nav))))
            .child(reachable(main))
            .children(drawer::view(t, cx, now))
            .child(ring),
    )
}

/// The search and sort row shows once there is something to search, a field that is not drawn cannot hold the keys.
pub fn shows_tools(has_docs: bool, has_folders: bool) -> bool {
    has_docs || has_folders
}

/// The indexes of the examples whose name matches the search.
pub fn matching_examples(query: &str) -> Vec<usize> {
    examples_named(&i18n::current(), query)
}

/// Matched by the name in `catalog`'s language or the English one.
fn matches_name(catalog: &i18n::Catalog, key: &str, query: &str) -> bool {
    list::matches_query(&catalog.text(key, &[]), query) || list::matches_query(&i18n::english(key, &[]), query)
}

fn examples_named(catalog: &i18n::Catalog, query: &str) -> Vec<usize> {
    let hit = |i: &usize| matches_name(catalog, &format!("home.example.{}.name", EXAMPLES[*i].key), query);
    (0..EXAMPLES.len()).filter(hit).collect()
}

/// The margin at Home's sides.
fn inset() -> f32 {
    if compact::on() {
        S_3
    } else {
        S_5
    }
}

fn field(t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .h(px(compact::press(28.)))
        .px(px(S_3))
        .rounded(px(R_LG))
        .squircle()
        .bg(t.field_bg)
        .border_1()
        .border_color(t.field_edge)
}

/// Behind Home: the theme's paper, the 3D view dimmed, or the stored picture under a veil of the paper. A picture
/// that is not there falls back to the paper.
fn backdrop(t: &Theme) -> AnyElement {
    let layer = || div().absolute().size_full();
    match background::get() {
        Background::Workspace => Some(layer().bg(t.bg.alpha(0.9)).into_any_element()),
        Background::Image => background::image_path().map(|picture| {
            layer()
                .bg(t.bg)
                .child(img(picture).absolute().size_full().object_fit(ObjectFit::Cover))
                .child(layer().bg(t.bg.alpha(0.55)))
                .into_any_element()
        }),
        Background::Paper => None,
    }
    .unwrap_or_else(|| layer().bg(t.bg).into_any_element())
}

fn tools(t: &Theme, search: &Entity<InputState>, sort: Option<Sort>, in_folder: bool) -> Div {
    let search = field(t).flex_1().min_w_0().max_w(px(360.)).child(icon("search", 13., t.text_dim)).child(
        div()
            .flex_1()
            .min_w_0()
            .child(Input::new(search).appearance(false).bordered(false).focus_bordered(false).text_size(px(FS_SMALL))),
    );
    let sort_el = sort.map(|sort| {
        let el = field(t)
            .id("home-sort")
            .gap(px(S_1))
            .cursor_pointer()
            .child(text(t, FS_SMALL).child(sort_label(sort)))
            .child(icon("caretDown", 12., t.text_dim))
            .on_click(move |e, window, cx| {
                let rows = Sort::ALL
                    .into_iter()
                    .filter(|&m| !in_folder || m != Sort::Opened)
                    .map(|m| {
                        let mut item = crate::overlay::MenuItem::call(sort_label(m), move |_, cx| set_sort(cx, m));
                        item.checked = Some(m == sort);
                        crate::overlay::MenuRow::Item(item)
                    })
                    .collect();
                crate::overlay::open_menu(window, cx, e.position(), rows);
            });
        reach::reached("home-sort", el)
    });
    div()
        .flex()
        .items_center()
        .gap(px(S_3))
        .mx(px(inset()))
        .mb(px(S_2))
        .when(!compact::on(), |d| d.p(px(S_2)))
        .child(search)
        .children(sort_el)
}

fn block(t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(S_2))
        .max_w(px(720.))
        .mx(px(inset()))
        .mt(px(S_3))
        .p(px(S_4))
        .rounded(px(FLOAT_RADIUS))
        .squircle()
        .bg(t.float_bg_solid)
        .shadow(t.float_shadow.clone())
}

fn welcome_block(t: &Theme) -> Div {
    block(t)
        .items_start()
        .child(text(t, FS_TITLE).font_weight(W_SEMIBOLD).child(i18n::t("home.welcome.title")))
        .child(text(t, FS_SMALL).text_color(t.text_dim).child(i18n::t("home.welcome.textNoGuide")))
        .child(
            div()
                .flex()
                .gap(px(S_2))
                .child(reach::reached(
                    "home-welcome-manual",
                    button(t, "home-welcome-manual", i18n::t("home.welcome.manual"), false, true)
                        .on_click(run("manual")),
                ))
                .child(reach::reached(
                    "home-welcome-hide",
                    button(t, "home-welcome-hide", i18n::t("home.welcome.hide"), false, true)
                        .debug_selector(|| "home-welcome-hide".into())
                        .on_click(|_, _, cx| {
                            welcome::close();
                            cx.global_mut::<State>().welcome_hidden = true;
                            cx.refresh_windows();
                        }),
                )),
        )
}

fn news_card(t: &Theme) -> Div {
    let groups = welcome::NOTES.iter().map(|g| {
        div()
            .flex()
            .flex_col()
            .gap(px(S_1))
            .pb(px(S_2))
            .child(
                text(t, FS_MICRO).font_weight(W_SEMIBOLD).text_color(t.text_dim).child(i18n::t(g.title).to_uppercase()),
            )
            .children(g.bullets.iter().map(|b| {
                div()
                    .flex()
                    .gap(px(S_2))
                    .child(text(t, FS_SMALL).text_color(t.text_dim).child("\u{2022}"))
                    .child(text(t, FS_SMALL).flex_1().min_w_0().child(i18n::t(b)))
            }))
    });
    block(t)
        .gap(px(S_3))
        .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).child(welcome::news_title(welcome::VERSION)))
        .child(div().id("home-news-body").max_h(px(240.)).overflow_y_scroll().flex().flex_col().children(groups))
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(S_2))
                .child(reach::reached(
                    "home-news-all",
                    button(t, "home-news-all", i18n::t("home.news.all"), false, true)
                        .on_click(|_, _, cx| cx.open_url(welcome::RELEASES_URL)),
                ))
                .child(reach::reached(
                    "home-news-hide",
                    button(t, "home-news-hide", i18n::t("home.news.hide"), false, true)
                        .debug_selector(|| "home-news-hide".into())
                        .on_click(|_, _, cx| hide_news(cx)),
                )),
        )
}

fn foot(t: &Theme) -> Div {
    let on = welcome::on_startup();
    let (edge, accent, ink) = (t.control_edge, t.accent, t.on_accent);
    let mark = div()
        .size(px(14.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(CHECK_R))
        .squircle()
        .border_1()
        .border_color(if on { accent } else { edge })
        .when(on, |d| d.bg(accent).child(icon("check", 11., ink)));
    let startup = text(t, FS_SMALL)
        .id("home-startup")
        .flex()
        .items_center()
        .gap(px(S_2))
        .cursor_pointer()
        .text_color(t.text_dim)
        .child(mark)
        .child(i18n::t("home.showOnStartup"))
        .on_click(move |_, _, cx| {
            welcome::set_on_startup(!on);
            cx.refresh_windows();
        });
    let report = text(t, FS_SMALL)
        .id("home-report")
        .cursor_pointer()
        .text_color(t.text_dim)
        .underline()
        .child(i18n::t("home.report"))
        .on_click(run("report-problem"));
    div().flex().child(
        div()
            .flex()
            .items_center()
            .gap(px(S_4))
            .mx(px(inset()))
            .mt(px(S_2))
            .mb(px(S_4))
            .px(px(S_3))
            .py(px(S_2))
            .rounded(px(R_PILL))
            .bg(t.float_bg_solid)
            .child(reach::reached("home-startup", startup))
            .child(reach::reached("home-report", report)),
    )
}

fn empty_line(t: &Theme, line: String) -> Div {
    text(t, FS_SMALL).px(px(inset())).py(px(S_3)).text_color(t.text_dim).child(line)
}

fn nav_row(t: &Theme, id: impl Into<ElementId>, glyph: &str, label: String, active: bool) -> Transition<Stateful<Div>> {
    let id = id.into();
    let ink = if active { t.accent_hot } else { t.text };
    let (hover, wash) = (t.hover_wash, t.accent_wash);
    let tag = id.clone();
    let el = text(t, FS_SMALL)
        .id(id.clone())
        .debug_selector(move || tag.to_string())
        .flex()
        .items_center()
        .gap(px(S_2))
        .h(px(compact::press(28.)))
        .px(px(S_3))
        .rounded(px(R_LG))
        .squircle()
        .min_w_0()
        .cursor_pointer()
        .text_color(ink)
        .when(active, |d| d.font_weight(W_SEMIBOLD))
        .child(icon(glyph, 14., ink))
        .child(div().min_w_0().truncate().child(label));
    crate::motion::hover(id, el, move |d, m| d.bg(mix(mix(Rgb::TRANSPARENT, hover, m.hover * (1. - m.on)), wash, m.on)))
        .on(active)
}

fn nav_heading(t: &Theme, key: &str) -> Div {
    text(t, FS_MICRO).px(px(S_3)).pb(px(S_1)).text_color(t.text_mute).child(i18n::t(key).to_uppercase())
}

/// What Home shows, for the row that stands for it.
#[derive(Clone, Copy)]
struct Nav<'a> {
    folder: Option<&'a Path>,
    /// Whether the deleted documents are shown, None with none to show.
    bin: Option<bool>,
}

fn deleted_row(t: &Theme, nav: Nav) -> Option<AnyElement> {
    let row = nav_row(t, "home-nav-deleted", "trash", i18n::t("home.deleted.title"), nav.bin?)
        .on_click(|_, _, cx| show_deleted(cx));
    Some(reach::reached("home-nav-deleted", row).into_any_element())
}

/// The recent documents and the folders beside each other, where there is no room for [`side`].
fn places(t: &Theme, saved: &[folders::HomeFolder], nav: Nav) -> Stateful<Div> {
    let row = div().id("home-places").flex().flex_none().gap(px(S_1)).px(px(inset())).overflow_x_scroll();
    row.children(place_rows(t, saved, nav).into_iter().chain(deleted_row(t, nav)).map(|r| div().flex_none().child(r)))
}

fn place_rows(t: &Theme, saved: &[folders::HomeFolder], nav: Nav) -> Vec<AnyElement> {
    let shown = nav.folder;
    let recent = shown.is_none() && nav.bin != Some(true);
    let recent_row = nav_row(t, "home-nav-recent", "history", i18n::t("home.nav.recent"), recent)
        .on_click(|_, _, cx| show_folder(cx, None));
    let recent_row = reach::reached("home-nav-recent", recent_row).into_any_element();
    let folder_rows = saved.iter().enumerate().map(|(i, f)| {
        let (open, menu, tip) = (f.path.clone(), f.path.clone(), f.path.display().to_string());
        let row =
            nav_row(t, ("home-nav-folder", i), "open", folders::folder_name(&f.path), shown == Some(f.path.as_path()))
                .tooltip(crate::ui::tooltip::text(tip))
                .on_click(move |_, _, cx| show_folder(cx, Some(open.clone())))
                .on_mouse_down(MouseButton::Right, move |e, window, cx| {
                    use crate::overlay::{MenuItem, MenuRow};
                    let dir = menu.clone();
                    let rows = vec![MenuRow::Item(MenuItem::call(i18n::t("home.folderMenu.remove"), move |_, cx| {
                        remove_folder(cx, &dir)
                    }))];
                    crate::overlay::open_menu(window, cx, e.position, rows);
                    cx.stop_propagation();
                });
        reach::reached(("home-nav-folder", i), row).into_any_element()
    });
    std::iter::once(recent_row).chain(folder_rows).collect()
}

fn side(t: &Theme, saved: &[folders::HomeFolder], nav: Nav) -> Div {
    let mut rows = place_rows(t, saved, nav).into_iter();
    let recent_row = rows.next();
    // A phone gives an app single files, never a folder.
    let add_row = (!cfg!(any(target_os = "android", target_os = "ios"))).then(|| {
        let row = nav_row(t, "home-nav-add", "plus", i18n::t("home.nav.addFolder"), false)
            .on_click(|_, window, cx| add_folder(window, cx));
        reach::reached("home-nav-add", row)
    });
    solid_card(t)
        .bg(t.float_bg_solid)
        .w(px(SIDE_W))
        .flex_none()
        .m(px(FLOAT_GAP))
        .px(px(S_4))
        .py(px(S_5))
        .gap(px(S_4))
        .child(
            img(match t.mode {
                Mode::Dark => "brand/fundacad-lockup-home.svg",
                Mode::Light => "brand/fundacad-lockup-home-light.svg",
            })
            .h(px(LOGO_H))
            .w(px(LOGO_W.min(SIDE_W - 2. * S_4)))
            .flex_none(),
        )
        .child(
            div()
                .id("home-nav")
                .flex()
                .flex_col()
                .gap(px(S_0))
                .min_h_0()
                .overflow_y_scroll()
                // Room for the focus outline, which the scroll would clip.
                .p(px(S_1))
                .m(-px(S_1))
                .child(nav_heading(t, "home.documents"))
                .children(recent_row)
                .children(deleted_row(t, nav))
                .child(nav_heading(t, "home.nav.folders").mt(px(S_3)))
                .children(rows)
                .children(add_row),
        )
}

/// FundaCAD 1's `.home-new-card`: the glyph over its name, centred, with no picture well.
fn new_strip(t: &Theme) -> Div {
    let tile = |id: &'static str, glyph: &'static str, name: String, line: Option<String>| {
        if compact::on() {
            return card(t, id)
                .flex_row()
                .items_center()
                .justify_center()
                .h(px(compact::TARGET))
                .px(px(S_4))
                .pb(px(0.))
                .gap(px(S_2))
                .child(icon(glyph, 18., t.text_dim))
                .child(text(t, FS_BODY).whitespace_nowrap().child(name));
        }
        let pic_w = NEW_W - 2. * S_3;
        card(t, id)
            .w(px(NEW_W))
            .min_h(px(NEW_H))
            .items_center()
            .px(px(S_3))
            .py(px(S_2))
            .gap(px(S_2))
            .child(
                div()
                    .w(px(pic_w))
                    .h(px(pic_w * 5. / 8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(glyph, 24., t.text_dim)),
            )
            .child(text(t, 12.).child(name))
            .children(line.map(|l| {
                text(t, 10.).mt(px(-S_1)).text_center().line_height(rems(1.3)).text_color(t.text_dim).child(l)
            }))
    };
    div()
        .flex()
        .gap(px(S_3))
        .child(reach::reached(
            "home-new",
            tile("home-new", "plus", i18n::t("home.new.blank"), None).on_click(run("new")),
        ))
        .child(reach::reached(
            "home-open",
            tile("home-open", "open", i18n::t("home.new.open"), Some(i18n::t("home.new.takesDocumentsStl")))
                .on_click(run("open")),
        ))
}

fn section(t: &Theme, label: String) -> Div {
    div().flex().px(px(inset())).pt(px(S_2)).child(
        div()
            .rounded(px(R_PILL))
            .bg(t.float_bg_solid)
            .px(px(S_3))
            .py(px(S_1))
            .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).text_color(t.text_dim).child(label)),
    )
}

/// A tile's width, in the compact shell as many as fit side by side with none left over.
fn card_w() -> f32 {
    let now = compact::now();
    if !now.on {
        return CARD_W;
    }
    let room = now.w - now.safe.left - now.safe.right - 2. * inset();
    let across = ((room + S_3) / (CARD_MIN + S_3)).floor().max(1.);
    ((room - (across - 1.) * S_3) / across).floor()
}

fn grid() -> Div {
    let gap = if compact::on() { S_3 } else { S_4 };
    div().flex().flex_wrap().gap(px(gap)).px(px(inset())).pt(px(S_3)).pb(px(inset()))
}

/// A tile of glass that does not blur, Home scrolls and a blurred patch would not follow the clip.
fn card(t: &Theme, id: impl Into<ElementId>) -> Transition<Stateful<Div>> {
    let id = id.into();
    let tag = id.clone();
    let el = div()
        .id(id.clone())
        .debug_selector(move || tag.to_string())
        .flex()
        .flex_col()
        .flex_none()
        .pb(px(S_3))
        .gap(px(S_0))
        .overflow_hidden()
        .rounded(px(R_LG))
        .squircle()
        .shadow(t.float_shadow.clone())
        .cursor_pointer();
    hover_bg(id, el, t.float_bg_solid, t.raised)
}

fn picture(t: &Theme, glyph: &str) -> Div {
    div()
        .h(px(card_w() * 5. / 8.))
        .mb(px(S_2))
        .flex()
        .items_center()
        .justify_center()
        .rounded_tl(px(R_LG))
        .rounded_tr(px(R_LG))
        .squircle()
        .bg(t.panel_2)
        .child(icon(glyph, 36., t.text_dim))
}

/// A document's picture, or FundaCAD 1's placeholder: the body glyph on the 3D view's colour the picture is drawn over.
fn doc_picture(t: &Theme, pic: Option<Arc<Image>>) -> Div {
    let d = div().h(px(card_w() * 5. / 8.)).mb(px(S_2)).flex().items_center().justify_center().bg(t.viewport_bg);
    let d = d.rounded_tl(px(R_LG)).rounded_tr(px(R_LG)).squircle().overflow_hidden();
    match pic {
        Some(pic) => d.child(
            img(pic).size_full().object_fit(ObjectFit::Cover).rounded_tl(px(R_LG)).rounded_tr(px(R_LG)).squircle(),
        ),
        None => d.child(icon("body", 36., t.text_dim)),
    }
}

fn card_line(t: &Theme, fs: f32) -> Div {
    let d = text(t, fs).px(px(S_3)).min_w_0().truncate();
    if fs == FS_BODY {
        d.font_weight(W_SEMIBOLD)
    } else {
        d.text_color(t.text_dim)
    }
}

struct CardPlace {
    in_folder: bool,
    badge: Option<&'static str>,
    /// Its Versions button takes the keys.
    keys: bool,
}

fn doc_card(t: &Theme, i: usize, e: &Entry, pic: Option<Arc<Image>>, now: u64, place: CardPlace) -> impl IntoElement {
    let CardPlace { in_folder, badge, keys } = place;
    let missing = e.missing;
    let path = e.path.clone();
    let menu_path = e.path.clone();
    let (drawer_path, drawer_name, menu_name) = (e.path.clone(), e.name.clone(), e.name.clone());
    let tip = e.path.display().to_string();
    let when = card_when(now, e.opened_at, e.edited_at);
    let el = card(t, ("home-doc", i))
        .w(px(card_w()))
        .when(missing, |d| d.opacity(0.55))
        .tooltip(crate::ui::tooltip::text(tip))
        .child(doc_picture(t, pic))
        .when_some(badge, |d, key| {
            d.relative().child(
                div()
                    .absolute()
                    .top(px(S_2))
                    .left(px(S_2))
                    .px(px(S_2))
                    .py(px(S_0))
                    .rounded(px(R_PILL))
                    .bg(t.float_bg_solid)
                    .child(text(t, FS_MICRO).font_weight(W_SEMIBOLD).child(i18n::t(key))),
            )
        })
        .child(card_line(t, FS_BODY).child(e.name.clone()))
        .child(card_line(t, FS_MICRO).child(e.folder.clone()))
        .child(card_line(t, FS_MICRO).child(when))
        .on_click(move |_, window, cx| open_path(path.clone(), window, cx))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            crate::overlay::open_menu(
                window,
                cx,
                e.position,
                doc_menu(menu_path.clone(), &menu_name, missing, in_folder),
            );
            cx.stop_propagation();
        })
        .when(!missing, |d| {
            d.relative().group(CARD_GROUP).child(
                div()
                    .absolute()
                    .top(px(S_2))
                    .right(px(S_2))
                    .opacity(if compact::on() { 1. } else { 0.5 })
                    .group_hover(CARD_GROUP, |s| s.opacity(1.))
                    .child(
                        reach::reached(
                            ("home-doc-versions", i),
                            icon_button(t, ("home-doc-versions", i), "versions", 26., 14., t.text)
                                .debug_selector(move || format!("home-doc-versions-{i}"))
                                .bg(t.float_bg_solid)
                                .tooltip(crate::ui::tooltip::text(i18n::t("home.card.versions")))
                                .on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    drawer::show(cx, drawer_path.clone(), drawer_name.clone());
                                }),
                        )
                        .claim(keys),
                    ),
            )
        });
    reach::reached(("home-doc", i), el)
}

const CARD_GROUP: &str = "home-card";

fn open_path(path: PathBuf, window: &mut Window, cx: &mut App) {
    crate::files::open_recent_path(path, window, cx);
}

fn doc_menu(path: PathBuf, name: &str, missing: bool, in_folder: bool) -> Vec<crate::overlay::MenuRow> {
    use crate::overlay::{MenuItem, MenuRow};
    let (open, gone, versions, copied) = (path.clone(), path.clone(), path.clone(), path.clone());
    let mut rows = vec![MenuRow::Item(MenuItem::call(i18n::t("home.menu.open"), move |window, cx| {
        open_path(open.clone(), window, cx)
    }))];
    if !missing {
        let name = name.to_string();
        rows.push(MenuRow::Item(MenuItem::call(i18n::t("home.menu.versions"), move |_, cx| {
            drawer::show(cx, versions.clone(), name.clone())
        })));
    }
    if !in_folder {
        rows.push(MenuRow::Item(MenuItem::call(i18n::t("home.menu.remove"), move |_, cx| {
            recent::forget(cx, &gone);
            cx.refresh_windows();
        })));
    }
    rows.extend([
        MenuRow::Separator,
        MenuRow::Item(MenuItem::call(i18n::t("home.menu.copyPath"), move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(copied.display().to_string()));
        })),
    ]);
    if !missing {
        rows.extend(deleted_view::row(path, name.to_string()));
    }
    rows
}

/// The guided bracket, which starts a document of its own.
fn guided_card(t: &Theme) -> impl IntoElement {
    let id = "home-first-bracket";
    let el = card(t, id)
        .w(px(card_w()))
        .tooltip(crate::ui::tooltip::text(i18n::t("home.firstBracket.hint")))
        .child(picture(t, "play"))
        .child(card_line(t, FS_BODY).child(i18n::t("home.firstBracket.name")))
        .child(card_line(t, FS_MICRO).child(i18n::t("home.firstBracket.caption")))
        .on_click(run("first-bracket"));
    reach::reached(id, el)
}

fn examples(t: &Theme, guided: bool, shown: &[usize]) -> Div {
    grid().children(guided.then(|| guided_card(t))).children(shown.iter().map(|&i| {
        let ex = &EXAMPLES[i];
        let ready = ex.text.is_some();
        let hint = ex.line("hint");
        let el = card(t, ex.id)
            .w(px(card_w()))
            .when(!ready, |d| d.opacity(0.55).cursor_default())
            .tooltip(crate::ui::tooltip::text(hint))
            .child(picture(t, ex.icon))
            .child(card_line(t, FS_BODY).child(ex.line("name")))
            .child(card_line(t, FS_MICRO).child(ex.line("caption")))
            .when(ready, |d| {
                d.on_click(move |_, window, cx| {
                    if let Some(doc) = example_doc(&EXAMPLES[i]) {
                        start_example(doc, window, cx);
                    }
                })
            });
        if ready {
            reach::reached(ex.id, el).into_any_element()
        } else {
            el.into_any_element()
        }
    }))
}
