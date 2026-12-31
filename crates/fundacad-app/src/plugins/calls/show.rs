//! What a package has under way, what it was allowed and what it did, as its panel and Preferences show them.

#[cfg(test)]
#[path = "show_tests.rs"]
mod tests;

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::{cancel, revoked};
use crate::i18n::{t, tr};
use crate::overlay::{toast, Toast};
use crate::plugins::ledger::{self, lock, Deed, Key, LOCAL, NETWORK, PROGRAM};
use crate::plugins::onshape::keystore;
use crate::plugins::running::{self, Running};
use crate::plugins::Manifest;
use crate::theme::{Theme, FS_MICRO, FS_SMALL, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::button::Size;
use crate::ui::{text, Button, Checkbox, Control as _, Variant};

/// A job is shown once it runs this long, so a quick one does not flash.
pub const AFTER: Duration = Duration::from_secs(1);
/// Lines of the record shown until all are asked for.
const FEW: usize = 6;

/// The plugins whose whole record is shown.
#[derive(Default)]
struct Whole(Vec<String>);

impl Global for Whole {}

pub fn size(bytes: u64) -> String {
    match bytes {
        b if b < 1000 => format!("{b} B"),
        b if b < 999_500 => format!("{:.0} KB", b as f64 / 1e3),
        b => format!("{:.1} MB", b as f64 / 1e6),
    }
}

fn dim(th: &Theme, s: impl Into<SharedString>) -> Div {
    text(th, FS_MICRO).text_color(th.text_mute).child(s.into())
}

/// The jobs under way for a while, each with how far it is and Cancel.
pub fn jobs(r: &Rc<Running>, surface: &str, th: &Theme) -> Option<AnyElement> {
    let jobs = r.calls().jobs.borrow();
    let rows: Vec<Div> = jobs
        .iter()
        .filter(|j| j.began.elapsed() >= AFTER)
        .map(|j| {
            let (weak, request) = (Rc::downgrade(r), j.request);
            let (done, total) = j.far;
            let pct = total.filter(|n| *n > 0).map(|n| (done.min(n) * 100 / n) as u8);
            let far = pct.map(|p| format!("{p} %")).or_else(|| (done > 0).then(|| size(done)));
            let stop = Button::new(SharedString::from(format!("job-{surface}-{}-{request}", r.id)), t("common.cancel"))
                .icon("close")
                .size(Size::Pref)
                .variant(Variant::Secondary)
                .on_click(move |_, _, cx| {
                    if let Some(r) = weak.upgrade() {
                        cancel(&r, request, cx);
                    }
                });
            let line = div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(text(th, FS_SMALL).flex_1().min_w_0().child(j.text.clone()))
                .children(far.map(|f| dim(th, f).flex_none()))
                .child(stop);
            div()
                .flex()
                .flex_col()
                .gap(px(S_1))
                .child(line)
                .children(pct.map(|p| crate::shell::transfer::busy_bar(th, p)))
        })
        .collect();
    (!rows.is_empty()).then(|| div().flex().flex_col().gap(px(S_2)).children(rows).into_any_element())
}

fn head(th: &Theme, s: String) -> Div {
    text(th, FS_SMALL).font_weight(W_SEMIBOLD).child(s)
}

fn item_row(th: &Theme, title: String, below: String, control: impl IntoElement) -> Div {
    let words = div().flex().flex_col().flex_1().min_w_0().child(text(th, FS_SMALL).child(title)).child(dim(th, below));
    div().flex().items_center().gap(px(S_3)).child(words).child(div().flex_none().child(control))
}

/// A thing the person answered for: its name and what it is.
fn named(grant: &str, item: &str) -> (String, String) {
    match grant {
        PROGRAM => (super::programs::label(Path::new(item)), item.to_owned()),
        LOCAL => (item.to_owned(), t("plugins.access.local")),
        _ => (item.to_owned(), t("plugins.access.network")),
    }
}

fn switch_row(id: &str, grant: &'static str, item: String, on: bool, th: &Theme) -> Div {
    let (title, below) = named(grant, &item);
    let el = SharedString::from(format!("access-{id}-{grant}-{item}"));
    let id = id.to_owned();
    let flip = Checkbox::new(el, on).on_click(move |_, _, cx| {
        let ledger = ledger::of(&id, cx);
        lock(&ledger).set(grant, &item, !on);
        if let Some(r) = running::running(cx, &id).filter(|_| on) {
            revoked(&r, grant, &item, cx);
        }
        cx.refresh_windows();
    });
    item_row(th, title, below, flip)
}

fn key_row(id: &str, name: String, key: Key, th: &Theme) -> Div {
    let el = SharedString::from(format!("access-{id}-key-{name}"));
    let id = id.to_owned();
    let forget = Button::new(el, t("plugins.access.forget"))
        .icon("trash")
        .size(Size::Pref)
        .variant(Variant::Secondary)
        .on_click(move |_, _, cx| forget_key(id.clone(), name.clone(), cx));
    item_row(th, key.label, tr!("plugins.access.key", origin = key.origin), forget)
}

/// Takes a key out of the keychain, then off the plugin's list.
pub fn forget_key(id: String, name: String, cx: &mut App) {
    let ledger = ledger::of(&id, cx);
    cx.spawn(async move |cx| {
        let n = name.clone();
        let gone = cx.background_spawn(async move { keystore::erase(&id, &n) }).await;
        cx.update(|cx| match gone {
            Ok(()) => {
                lock(&ledger).keep_key(&name, None);
                cx.refresh_windows();
            }
            Err(why) => toast(cx, Toast::error(why)),
        });
    })
    .detach();
}

/// One line of the record in plain words.
pub fn line(d: &Deed) -> String {
    let target = match d.what.as_str() {
        ledger::DID_START => super::programs::label(Path::new(&d.target)),
        ledger::DID_ALLOW | ledger::DID_REFUSE if Path::new(&d.target).is_absolute() => {
            super::programs::label(Path::new(&d.target))
        }
        _ => d.target.clone(),
    };
    match (d.what.as_str(), d.ok) {
        (ledger::DID_REQUEST, true) => tr!("plugins.did.request", target = &target),
        (ledger::DID_REQUEST, false) => tr!("plugins.did.requestFailed", target = &target),
        (ledger::DID_START, true) => tr!("plugins.did.start", target = &target),
        (ledger::DID_START, false) => tr!("plugins.did.startFailed", target = &target),
        (ledger::DID_ALLOW, _) => tr!("plugins.did.allow", target = &target),
        (ledger::DID_REFUSE, _) => tr!("plugins.did.refuse", target = &target),
        (ledger::DID_FORGET, _) => tr!("plugins.did.forget", target = &target),
        (ledger::DID_SAVE, _) => tr!("plugins.did.save", target = &target),
        _ => tr!("plugins.did.export", target = &target),
    }
}

fn numbers(d: &Deed, now: u64) -> String {
    let mut parts = Vec::new();
    if d.times > 1 {
        parts.push(format!("{}\u{d7}", d.times));
    }
    if d.bytes > 0 {
        parts.push(size(d.bytes));
    }
    if d.ms >= 100 {
        parts.push(format!("{:.1} s", d.ms as f64 / 1e3));
    }
    parts.push(crate::home::when(now, d.at));
    parts.join(" \u{b7} ")
}

fn did(id: &str, record: &[Deed], th: &Theme, cx: &mut App) -> Div {
    let whole = cx.default_global::<Whole>().0.iter().any(|w| w == id);
    let now = ledger::now();
    let rows = record.iter().rev().take(if whole { usize::MAX } else { FEW }).map(|d| {
        div()
            .flex()
            .gap(px(S_3))
            .child(text(th, FS_SMALL).text_color(th.text_dim).flex_1().min_w_0().child(line(d)))
            .child(dim(th, numbers(d, now)).flex_none())
    });
    let (more, clear) = (id.to_owned(), id.to_owned());
    let label = if whole { t("plugins.record.fewer") } else { tr!("plugins.record.all", n = record.len()) };
    let more = (record.len() > FEW).then(|| {
        Button::new(SharedString::from(format!("record-all-{id}")), label).variant(Variant::Link).on_click(
            move |_, _, cx| {
                let shown = &mut cx.default_global::<Whole>().0;
                match shown.iter().position(|w| *w == more) {
                    Some(i) => drop(shown.remove(i)),
                    None => shown.push(more.clone()),
                }
                cx.refresh_windows();
            },
        )
    });
    let clear = Button::new(SharedString::from(format!("record-clear-{id}")), t("plugins.record.clear"))
        .icon("trash")
        .size(Size::Pref)
        .variant(Variant::Secondary)
        .on_click(move |_, _, cx| {
            let ledger = ledger::of(&clear, cx);
            lock(&ledger).clear_record();
            cx.refresh_windows();
        });
    let title = head(th, t("plugins.record.title")).flex_1();
    div()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .child(div().flex().items_center().child(title).when(!record.is_empty(), |d| d.child(clear)))
        .when(record.is_empty(), |d| d.child(dim(th, t("plugins.record.none"))))
        .children(rows)
        .children(more.map(|m| div().flex().child(m)))
}

/// The addresses, programs and keys the person answered for, each to be taken back, and what the plugin did.
pub fn access(m: &Manifest, th: &Theme, cx: &mut App) -> Option<AnyElement> {
    let asks = ledger::asks(m);
    let ledger = ledger::of(&m.id, cx);
    let ledger = lock(&ledger);
    if !asks && ledger.record().is_empty() {
        return None;
    }
    let mut rows: Vec<Div> = [NETWORK, LOCAL, PROGRAM]
        .into_iter()
        .flat_map(|g| ledger.items(g).into_iter().map(move |(item, on)| (g, item, on)))
        .map(|(g, item, on)| switch_row(&m.id, g, item, on, th))
        .collect();
    rows.extend(ledger.keys().into_iter().map(|(name, key)| key_row(&m.id, name, key, th)));
    let record = ledger.record().to_vec();
    drop(ledger);
    let allowed = asks.then(|| {
        div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(head(th, t("plugins.access.title")))
            .when(rows.is_empty(), |d| d.child(dim(th, t("plugins.access.none"))))
            .children(rows)
    });
    let did = did(&m.id, &record, th, cx);
    Some(div().flex().flex_col().gap(px(S_3)).p(px(S_3)).children(allowed).child(did).into_any_element())
}
