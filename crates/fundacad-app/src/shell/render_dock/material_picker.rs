//! The material picker: which of the library's materials a Library material node brings in or a mix takes.

#[cfg(test)]
#[path = "material_picker_tests.rs"]
mod tests;

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use serde_json::Value;

use super::materials::mat_groups::label;
use super::materials::mat_tiles::picture;
use super::materials::{finish_words, matches};
use super::previews::{self, key::appearance_key, Shown, Slot};
use super::shader_editor;
use super::source_picker::{line_of, step, Close, Down, Left, Pick, Right, Up, Way, COLS, CONTEXT, PIC_R, TILE_W, W};
use crate::i18n::{t as t_, tr};
use crate::overlay::{self, Toast};
use crate::theme::{inner_radius, Theme, FS_SMALL, R_MD, S_0, S_1, S_2, S_3};
use crate::ui::popover::Popover;
use crate::ui::section::{self, Section};
use crate::ui::tokens::{BORDER, FS_11, Z_POPOVER};
use crate::ui::{icon, text, tooltip};
use crate::viewport::material::{self, Finish};
use crate::viewport::trace::feed::page_material;
use crate::viewport::{material_groups, shader_graph, Viewport};

const LIST_MAX: f32 = 380.;
const PICTURE_H: f32 = 84.;

type Choose = Rc<dyn Fn(&str, &mut App)>;

struct Open {
    /// The material the picked one goes into, not offered itself.
    own: String,
    /// The one there now.
    current: Option<String>,
    at: Point<Pixels>,
    choose: Choose,
    input: Entity<InputState>,
    back: Option<FocusHandle>,
    active: usize,
    scroll: ScrollHandle,
    _events: Subscription,
}

#[derive(Default)]
struct Picker(Option<Open>);

impl Global for Picker {}

fn now(cx: &App) -> Option<&Open> {
    cx.try_global::<Picker>()?.0.as_ref()
}

pub fn is_open(cx: &App) -> bool {
    now(cx).is_some()
}

/// A material offered and how it looks.
struct Offer {
    id: String,
    name: String,
    look: Finish,
}

/// The materials other than `own` that `query` finds, by group.
fn offers(library: &[Value], own: &str, query: &str) -> Vec<(String, Vec<Offer>)> {
    let others: Vec<&Value> = library.iter().filter(|m| material::id_of(m).is_some_and(|id| id != own)).collect();
    let offer = |m: &&Value| {
        let (name, look) = (material::name_of(m).to_string(), material::finish_in(m, library)?);
        let found = matches(query, &name, &finish_words(&look), look.base_color);
        found.then(|| Offer { id: material::id_of(m).unwrap_or_default().to_string(), name, look })
    };
    let groups = material_groups::grouped(&others).into_iter();
    let groups = groups.map(|(g, of)| (label(g), of.iter().filter_map(offer).collect::<Vec<_>>()));
    groups.filter(|(_, of)| !of.is_empty()).collect()
}

fn listed(vp: &Entity<Viewport>, cx: &App) -> Option<Vec<(String, Vec<Offer>)>> {
    let p = now(cx)?;
    Some(offers(&material::library(vp.read(cx).doc()), &p.own, &p.input.read(cx).value()))
}

/// Opens the picker at a point of the window, `choose` run with the material picked.
pub fn open(
    vp: &Entity<Viewport>,
    own: &str,
    current: Option<&str>,
    at: Point<Pixels>,
    choose: impl Fn(&str, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let at = window.from_area_at(at);
    let library = material::library(vp.read(cx).doc());
    let groups = offers(&library, own, "");
    let sizes: Vec<_> = groups.iter().map(|(_, of)| of.len()).collect();
    let on = groups.iter().flat_map(|(_, of)| of).position(|o| Some(o.id.as_str()) == current);
    let scroll = ScrollHandle::new();
    if let Some(on) = on {
        scroll.scroll_to_item(line_of(&sizes, on));
    }
    let back = window.focused(cx);
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(t_("render.mat.search")));
    input.update(cx, |s, cx| s.focus(window, cx));
    let events = cx.subscribe(&input, |_, e: &InputEvent, cx| {
        if matches!(e, InputEvent::Change) {
            if let Some(p) = &mut cx.global_mut::<Picker>().0 {
                p.active = 0;
                p.scroll.set_offset(Point::default());
            }
            cx.refresh_windows();
        }
    });
    cx.set_global(Picker(Some(Open {
        own: own.into(),
        current: current.map(str::to_string),
        at,
        choose: Rc::new(choose),
        input,
        back,
        active: on.unwrap_or(0),
        scroll,
        _events: events,
    })));
    cx.refresh_windows();
}

/// Closes the picker and gives the keys back to what had them.
fn close(window: &mut Window, cx: &mut App) {
    if let Some(back) = take(cx).and_then(|p| p.back) {
        window.focus(&back, cx);
    }
}

/// Closes the picker for a document that went away.
pub fn forget(cx: &mut App) {
    take(cx);
}

fn take(cx: &mut App) -> Option<Open> {
    now(cx)?;
    let p = cx.global_mut::<Picker>().0.take();
    previews::want(Slot::Picker, vec![], cx);
    cx.refresh_windows();
    p
}

fn walk(vp: &Entity<Viewport>, way: Way, cx: &mut App) {
    let Some(groups) = listed(vp, cx) else { return };
    let sizes: Vec<_> = groups.iter().map(|(_, of)| of.len()).collect();
    if sizes.is_empty() {
        return;
    }
    if let Some(p) = &mut cx.global_mut::<Picker>().0 {
        p.active = step(&sizes, p.active, way);
        p.scroll.scroll_to_item(line_of(&sizes, p.active));
    }
    cx.refresh_windows();
}

/// Takes `id`, one that is itself made with the material is refused with the reason and the picker stays.
fn pick(vp: &Entity<Viewport>, id: &str, name: &str, window: &mut Window, cx: &mut App) {
    let Some((own, choose)) = now(cx).map(|p| (p.own.clone(), p.choose.clone())) else { return };
    if vp.read(cx).doc().is_some_and(|d| shader_graph::loops(d, &own, id)) {
        return overlay::toast(cx, Toast::error(tr!("shader.material.loop", name = name)));
    }
    close(window, cx);
    choose(id, cx);
}

/// Whether the material it is open for is still there and on screen.
fn lives(vp: &Entity<Viewport>, cx: &App) -> bool {
    let Some(p) = now(cx) else { return false };
    if p.own.is_empty() {
        return true;
    }
    let there = material::entry(vp.read(cx).doc(), &p.own).is_some();
    there && (super::library_shown(vp, cx) || shader_editor::shows(&p.own, cx))
}

/// The picker over the window, while it is open.
pub fn view(t: &Theme, vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    now(cx)?;
    if !lives(vp, cx) {
        close(window, cx);
        return None;
    }
    let groups = listed(vp, cx)?;
    let p = now(cx)?;
    let scope = (vp.entity_id().as_u64(), vp.read(cx).opened());
    let (mut lines, mut wanted, mut chosen): (Vec<AnyElement>, _, _) = (vec![], vec![], None);
    let (mut k, mut seen) = (0, 0);
    let top = p.scroll.top_item();
    for (group, of) in &groups {
        let caption = section::look(t, Section::Caption);
        let over = div().flex_none().pt(px(S_2)).pb(px(S_1)).text_size(px(caption.text)).text_color(caption.fg);
        let mut over = Some(over.child(group.to_uppercase()));
        for row in of.chunks(COLS) {
            if lines.len() < top {
                seen += row.len();
            }
            let mut line = div().flex_none().flex().gap(px(S_1)).pb(px(S_1));
            for one in row {
                let page = page_material(Some(&one.look));
                let key = appearance_key(&page);
                let shown = previews::shown(scope, &one.id, &key, cx);
                wanted.push((key, page));
                let (active, current) = (k == p.active, p.current.as_deref() == Some(one.id.as_str()));
                if active {
                    chosen = Some((one.id.clone(), one.name.clone()));
                }
                line = line.child(tile(t, vp, one, shown, (k, active, current)));
                k += 1;
            }
            lines.push(div().flex_none().flex().flex_col().children(over.take()).child(line).into_any_element());
        }
    }
    // The ones in sight are rendered first.
    let first = seen.min(wanted.len());
    wanted.rotate_left(first);
    if lines.is_empty() {
        let none = text(t, FS_SMALL).py(px(S_3)).text_color(t.text_mute).child(t_("render.mat.noMatch"));
        lines.push(none.into_any_element());
    }
    let list = div()
        .id("mp-list")
        .debug_selector(|| "mp-list".into())
        .flex()
        .flex_col()
        .max_h(px(LIST_MAX))
        .overflow_y_scroll()
        .track_scroll(&p.scroll)
        .children(lines);
    let search = div().flex_none().child(crate::ui::field::boxed(t, &p.input).text_size(px(FS_SMALL)));
    let body = div().w(px(W)).flex().flex_col().gap(px(S_2)).child(search).child(list);
    let at = p.at;
    previews::want(Slot::Picker, wanted, cx);
    let on_way = |way: Way| {
        let vp = vp.clone();
        move |cx: &mut App| walk(&vp, way, cx)
    };
    let (up, down) = (on_way(Way::Up), on_way(Way::Down));
    let (left, right) = (on_way(Way::Left), on_way(Way::Right));
    let vp = vp.clone();
    let pop = div()
        .key_context(CONTEXT)
        .debug_selector(|| "material-picker".into())
        .on_action(move |_: &Up, _, cx| up(cx))
        .on_action(move |_: &Down, _, cx| down(cx))
        .on_action(move |_: &Left, _, cx| left(cx))
        .on_action(move |_: &Right, _, cx| right(cx))
        .on_action(|_: &Close, window, cx| close(window, cx))
        .on_action(move |_: &Pick, window, cx| {
            if let Some((id, name)) = &chosen {
                pick(&vp, id, name, window, cx);
            }
        })
        // The press that closes it does nothing else.
        .on_mouse_down_out(|_, window, cx| {
            cx.stop_propagation();
            close(window, cx);
        })
        .child(Popover::new("material-picker").solid().child(body));
    let float = anchored().position(at).anchor(Anchor::TopLeft).snap_to_window_with_margin(px(S_2)).child(pop);
    Some(deferred(float).with_priority(Z_POPOVER).into_any_element())
}

fn tile(
    t: &Theme,
    vp: &Entity<Viewport>,
    one: &Offer,
    shown: Shown<std::sync::Arc<RenderImage>>,
    (k, active, current): (usize, bool, bool),
) -> AnyElement {
    let id = format!("mp-{}", one.id);
    let selector = id.clone();
    let tick = div()
        .absolute()
        .top(px(S_0))
        .right(px(S_0))
        .p(px(S_0))
        .rounded(px(inner_radius(PIC_R, S_0)))
        .squircle()
        .bg(t.panel_2)
        .child(icon("check", 12., t.accent));
    let edge = match (active, current) {
        (true, _) => t.accent,
        (_, true) => t.line_strong,
        _ => t.line,
    };
    let name = div()
        .min_w_0()
        .truncate()
        .text_size(px(FS_11))
        .text_color(if active || current { t.text } else { t.text_dim })
        .child(one.name.clone());
    let (vp, picked, called) = (vp.clone(), one.id.clone(), one.name.clone());
    div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .w(px(TILE_W))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .p(px(S_1))
        .rounded(px(R_MD))
        .squircle()
        .border(px(BORDER))
        .border_color(edge)
        .bg(if active { t.raised } else { t.panel_2 })
        .active(|s| s.bg(t.accent_tint))
        .cursor_pointer()
        .tooltip(tooltip::text(format!("{}, {}", one.name, finish_words(&one.look))))
        .on_hover(move |on, _, cx| {
            if *on && is_open(cx) {
                if let Some(p) = &mut cx.global_mut::<Picker>().0 {
                    p.active = k;
                }
                cx.refresh_windows();
            }
        })
        .on_click(move |_, window, cx| pick(&vp, &picked, &called, window, cx))
        .child(picture(shown, one.look.base_color, PIC_R, t).w_full().h(px(PICTURE_H)).when(current, |d| d.child(tick)))
        .child(name)
        .into_any_element()
}
