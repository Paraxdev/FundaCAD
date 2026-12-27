//! FundaCAD 1's VersionsDrawer: a Home document's branches and saved versions, with Restore, Open copy and Open on a
//! branch. A closed file is summarised off the UI thread, the open one is read live.

use std::path::PathBuf;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::versions::{branch_log, branch_names, Summary};
use super::State;
use crate::i18n::{self, tr};
use crate::motion::hover_bg;
use crate::theme::{
    Theme, FLOAT_CHIP_RADIUS, FLOAT_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, S_1, S_2, S_3, S_4, W_SEMIBOLD,
};
use crate::ui::{compact, icon_button, reach, text};

pub(super) enum Read {
    Loading,
    Ready(Summary),
    /// The old ZIP container, which only an open shows the versions of.
    Old,
    Failed,
}

pub(super) struct Drawer {
    path: PathBuf,
    name: String,
    read: Read,
    /// The branch whose versions are listed, None for the current one.
    picked: Option<String>,
    /// Opened from the viewport's Versions button, so closing goes back to the document.
    back: bool,
    pub(super) focus: FocusHandle,
    scroll: ScrollHandle,
    pub(super) claim: bool,
}

pub(super) fn show(cx: &mut App, path: PathBuf, name: String, back: bool) {
    let live = crate::files::current(cx).and_then(|f| f.read(cx).live_versions(&path, cx));
    let loading = live.is_none();
    let read = live.map_or(Read::Loading, Read::Ready);
    let focus = cx.focus_handle();
    cx.global_mut::<State>().drawer = Some(Drawer {
        path: path.clone(),
        name,
        read,
        picked: None,
        back,
        focus,
        scroll: ScrollHandle::new(),
        claim: true,
    });
    cx.refresh_windows();
    if !loading {
        return;
    }
    cx.spawn(async move |cx| {
        let at = path.clone();
        let summary = cx.background_spawn(async move { fundacad_format::summary::read_summary(&at) }).await;
        cx.update(|cx| {
            let Some(d) = cx.global_mut::<State>().drawer.as_mut().filter(|d| d.path == path) else { return };
            d.read = match summary {
                Ok(Some(s)) => Read::Ready(s),
                Ok(None) => Read::Old,
                Err(e) => {
                    log::warn!("the versions of {} could not be read: {e}", path.display());
                    Read::Failed
                }
            };
            cx.refresh_windows();
        });
    })
    .detach();
}

pub(super) fn close(window: &mut Window, cx: &mut App) {
    let Some(closed) = cx.global_mut::<State>().drawer.take() else { return };
    if closed.back {
        super::set(cx, false);
    } else if closed.focus.contains_focused(window, cx) {
        let state = cx.global_mut::<State>();
        state.drawer_closed = Some(closed.path);
        let focus = state.focus.clone();
        window.focus(&focus, cx);
    }
    cx.refresh_windows();
}

fn pick(cx: &mut App, branch: String) {
    if let Some(d) = cx.global_mut::<State>().drawer.as_mut() {
        d.picked = Some(branch);
    }
    cx.refresh_windows();
}

fn restore(path: PathBuf, id: String, copy: bool, window: &mut Window, cx: &mut App) {
    if let Some(files) = crate::files::current(cx) {
        crate::files::open_at_version(files, path, id, copy, window, cx);
    }
}

fn open_branch(path: PathBuf, name: String, window: &mut Window, cx: &mut App) {
    if let Some(files) = crate::files::current(cx) {
        crate::files::open_on_branch(files, path, name, window, cx);
    }
}

fn undo_keys() -> &'static str {
    if cfg!(target_os = "macos") {
        "\u{2318}Z"
    } else {
        "Ctrl+Z"
    }
}

fn note(t: &Theme, line: String) -> Div {
    text(t, FS_SMALL).text_color(t.text_dim).child(line)
}

fn section(t: &Theme, line: String) -> Div {
    text(t, FS_MICRO).mt(px(S_3)).font_weight(W_SEMIBOLD).text_color(t.text_dim).child(line.to_uppercase())
}

/// `.home-drawer-act`: a small outlined glass button.
fn act(
    t: &Theme,
    id: impl Into<ElementId>,
    label: String,
    tip: String,
) -> impl StatefulInteractiveElement + IntoElement {
    let id = id.into();
    let tag = id.clone();
    let el = text(t, FS_MICRO)
        .id(id.clone())
        .debug_selector(move || tag.to_string())
        .flex_none()
        .h(px(compact::press(24.)))
        .px(px(S_2))
        .flex()
        .items_center()
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .border_1()
        .border_color(t.line)
        .whitespace_nowrap()
        .cursor_pointer()
        .child(label)
        .tooltip(crate::ui::tooltip::text(tip));
    reach::reached(id.clone(), hover_bg(id, el, t.hover_wash, t.raised))
}

fn row() -> Div {
    div().flex().items_center().gap(px(S_2)).px(px(S_2)).py(px(S_1)).rounded(px(FLOAT_CHIP_RADIUS)).squircle().min_w_0()
}

pub(super) fn view(t: &Theme, cx: &App, now: u64) -> Option<reach::Reach> {
    let d = cx.global::<State>().drawer.as_ref()?;
    Some(reach::dialog(&d.focus, reach::pane(&d.scroll, body(t, d, now))))
}

fn body(t: &Theme, d: &Drawer, now: u64) -> Stateful<Div> {
    let mut body = div()
        .id("home-drawer")
        .track_focus(&d.focus)
        .track_scroll(&d.scroll)
        .absolute()
        .top(px(S_3))
        .right(px(S_3))
        .bottom(px(S_3))
        .w(px(340.))
        .when(compact::on(), |d| d.max_w(relative(0.94)))
        .p(px(S_4))
        .flex()
        .flex_col()
        .gap(px(S_1))
        .overflow_y_scroll()
        .rounded(px(FLOAT_RADIUS))
        .squircle()
        .bg(t.float_bg_solid)
        .border_1()
        .border_color(t.line)
        .shadow(t.float_shadow.clone())
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .mb(px(S_2))
                .child(text(t, FS_BODY).flex_1().min_w_0().truncate().font_weight(W_SEMIBOLD).child(d.name.clone()))
                .child(reach::reached(
                    "home-drawer-close",
                    icon_button(t, "home-drawer-close", "close", 24., 13., t.text_dim)
                        .debug_selector(|| "home-drawer-close".to_string())
                        .tooltip(crate::ui::tooltip::text(i18n::t("home.versions.close")))
                        .on_click(|_, window, cx| close(window, cx)),
                )),
        );
    let s = match &d.read {
        Read::Loading => return body.child(note(t, i18n::t("home.versions.loading"))),
        Read::Old => return body.child(note(t, i18n::t("home.versions.old"))),
        Read::Failed => return body.child(note(t, i18n::t("home.versions.failed"))),
        Read::Ready(s) if s.versions.is_empty() => return body.child(note(t, i18n::t("home.versions.none"))),
        Read::Ready(s) => s,
    };
    let shown = d.picked.clone().unwrap_or_else(|| s.current.clone());
    body = body.child(section(t, i18n::t("home.versions.branches")));
    for (i, b) in branch_names(s).into_iter().enumerate() {
        let on = b == shown;
        let (pick_b, open_b, path) = (b.clone(), b.clone(), d.path.clone());
        let show_tip = tr!("home.versions.showBranch", branch = &b);
        body = body.child(
            row()
                .when(on, |r| r.bg(t.accent_wash))
                .child(reach::reached(
                    ("home-branch", i),
                    text(t, FS_SMALL)
                        .id(("home-branch", i))
                        .debug_selector(move || format!("home-branch-{i}"))
                        .flex_1()
                        .min_w_0()
                        .min_h(px(compact::press(0.)))
                        .flex()
                        .items_center()
                        .gap(px(S_2))
                        .cursor_pointer()
                        .child(div().min_w_0().truncate().child(b.clone()))
                        .when(b == s.current, |r| {
                            r.child(text(t, 10.).text_color(t.text_dim).child(i18n::t("home.versions.current")))
                        })
                        .tooltip(crate::ui::tooltip::text(show_tip))
                        .on_click(move |_, _, cx| pick(cx, pick_b.clone())),
                ))
                .child(
                    act(
                        t,
                        ("home-branch-open", i),
                        i18n::t("home.versions.openBranch"),
                        tr!("home.versions.openBranchTip", branch = &b),
                    )
                    .on_click(move |_, window, cx| open_branch(path.clone(), open_b.clone(), window, cx)),
                ),
        );
    }
    body = body
        .child(section(t, tr!("home.versions.on", branch = &shown)))
        .child(text(t, FS_MICRO).text_color(t.text_dim).child(tr!("home.versions.hint", keys = undo_keys())));
    for (i, v) in branch_log(s, &shown).into_iter().enumerate() {
        let message = if v.message.is_empty() { i18n::t("home.versions.untitled") } else { v.message.clone() };
        let (restore_at, copy_at, restore_path, copy_path) =
            (v.id.clone(), v.id.clone(), d.path.clone(), d.path.clone());
        body = body.child(
            row()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(text(t, FS_SMALL).truncate().child(message))
                        .child(text(t, FS_MICRO).text_color(t.text_dim).child(super::when(now, v.time.max(0.) as u64))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(S_1))
                        .child(
                            act(
                                t,
                                ("home-version-restore", i),
                                i18n::t("home.versions.restore"),
                                i18n::t("home.versions.restoreTip"),
                            )
                            .on_click(move |_, window, cx| {
                                restore(restore_path.clone(), restore_at.clone(), false, window, cx)
                            }),
                        )
                        .child(
                            act(
                                t,
                                ("home-version-copy", i),
                                i18n::t("home.versions.copy"),
                                i18n::t("home.versions.copyTip"),
                            )
                            .on_click(move |_, window, cx| {
                                restore(copy_path.clone(), copy_at.clone(), true, window, cx)
                            }),
                        ),
                ),
        );
    }
    body
}

/// Shot steps: the drawer on the open document, and Restore of its current branch's oldest version.
#[cfg(feature = "shot")]
pub(super) fn register_shots(cx: &mut App) {
    use crate::commands::{register, Group};
    fn open_path(cx: &App) -> Option<PathBuf> {
        crate::files::current(cx).and_then(|f| f.read(cx).path().map(std::path::Path::to_path_buf))
    }
    register(cx, "shot-home-versions", "Home, versions drawer", Group::View, |_, cx| {
        if let Some(path) = open_path(cx) {
            super::set(cx, true);
            let name = super::list::display_name(&path);
            show(cx, path, name, false);
        }
    });
    register(cx, "shot-home-versions-restore", "Home, restore the oldest version", Group::View, |window, cx| {
        let Some(path) = open_path(cx) else { return };
        let Some(files) = crate::files::current(cx) else { return };
        let Some(s) = files.read(cx).live_versions(&path, cx) else { return };
        if let Some(oldest) = branch_log(&s, &s.current).last() {
            crate::files::open_at_version(files, path, oldest.id.clone(), false, window, cx);
        }
    });
}
