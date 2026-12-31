//! The library's part of the Material tab: the search, the materials on the model and the tiles.

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::Value;

use super::mat_foot::counts;
use super::previews::{self, Shown};
use super::{apply_picks, finish_words, mat_groups, mat_library, mat_state, matches, material, query, Search, Tab};
use crate::i18n::{t as t_, t_with};
use crate::motion;
use crate::shell::render_dock::{faded, hint, pane, tile_frame, tile_wash, Shell, CONTROL_R, FADE_H, PICTURE_R};
use crate::theme::{inner_radius, Rgb, Theme, FS_MICRO, FS_SMALL, S_0, S_1, S_2, S_3, S_4};
use crate::ui::look::Control as _;
use crate::ui::tokens::BORDER;
use crate::ui::{
    button::{Button, Size},
    compact, icon, text,
};
use crate::viewport::material_drop::{self, MaterialCarried};
use crate::viewport::material_groups;
use gpui_kit::component::input::Input;

pub(super) const BALL_BACKDROP: u32 = 0x24272b;
pub(super) const TILE_H: f32 = 142.;
pub(in crate::shell::render_dock) const TILE_PICTURE: f32 = 94.;
pub(super) const TILE_GAP: f32 = S_2;
const SEARCH_H: f32 = 32.;
pub(super) const HEAD_H: f32 = 28.;
const USED_H: f32 = 40.;
const USED_PICTURE: f32 = USED_H - 2. * (S_1 + BORDER);
/// Shorter than the peek of the next row, which would vanish in it.
pub(in crate::shell::render_dock) const LIBRARY_FADE: f32 = S_3;
/// The longest a used material's name gets, its count is shown whole.
const USED_NAME_W: f32 = 83.;
/// What stands over the first row of tiles, the same whatever is used or searched for.
pub(super) const ABOVE_TILES: f32 = S_3 + SEARCH_H + S_1 + HEAD_H + USED_H + S_2 + S_1 + HEAD_H;

/// The preview filling its box, rounded itself as a clip only cuts straight. Without a render it is a flat color,
/// not an empty box that reads as a failed image.
pub(in crate::shell::render_dock) fn picture(
    shown: Shown<Arc<RenderImage>>,
    color: u32,
    radius: f32,
    t: &Theme,
) -> Div {
    let frame = div().relative().flex_none().overflow_hidden().rounded(px(radius)).squircle();
    match shown {
        Shown::Image(i) | Shown::Held(i) => {
            // Note: in the flow an image takes the height of its own ratio, not the frame's.
            frame.bg(rgb(BALL_BACKDROP)).child(
                img(i).absolute().inset_0().size_full().rounded(px(radius)).squircle().object_fit(ObjectFit::Cover),
            )
        }
        Shown::Dot => frame.border_1().border_color(t.line).bg(rgb(color)),
    }
}

/// The caption over a list and what stands at its right end, a fixed height so the library's edge can be placed.
fn part_head(t: &Theme, label: String) -> Div {
    div()
        .h(px(compact::press(HEAD_H)))
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .child(text(t, 10.5).font_weight(crate::theme::W_BOLD).text_color(t.text_mute).child(label.to_uppercase()))
}

impl Shell {
    pub(super) fn library_part(&self, t: &Theme, tab: &Tab, cx: &App) -> AnyElement {
        let q = query(cx);
        let shows = |m: &&Value| {
            material::finish_in(m, tab.library)
                .is_some_and(|f| matches(&q, material::name_of(m), &finish_words(&f), f.base_color))
        };
        let shown: Vec<&Value> = tab.library.iter().filter(shows).collect();
        let used: Vec<&Value> =
            shown.iter().filter(|m| material::id_of(m).is_some_and(|id| tab.usage.contains_key(id))).copied().collect();
        let ids = |of: &[&Value]| -> Rc<Vec<String>> {
            Rc::new(of.iter().filter_map(|m| material::id_of(m)).map(str::to_string).collect())
        };
        let used_ids = ids(&used);
        let searched = !q.trim().is_empty();
        let sections = material_groups::grouped(&shown);
        let open = |g: Option<&str>| searched || mat_groups::is_open(g, cx);
        // A run picked with Shift goes over the tiles in sight.
        let in_sight: Vec<&Value> = sections.iter().filter(|(g, _)| open(*g)).flat_map(|(_, of)| of).copied().collect();
        let order = ids(&in_sight);

        let search = div()
            .debug_selector(|| "rd-mat-search".into())
            .h(px(compact::press(SEARCH_H)))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(S_1))
            .px(px(S_2))
            .rounded(px(CONTROL_R))
            .squircle()
            .bg(t.field_bg)
            .child(icon("search", S_4, t.text_mute))
            .children(cx.try_global::<Search>().map(|s| {
                div().debug_selector(|| "rd-mat-search-field".into()).flex_1().min_w_0().child(
                    Input::new(&s.0).appearance(false).bordered(false).focus_bordered(false).text_size(px(FS_SMALL)),
                )
            }));
        let vp = self.viewport.clone();
        let like = tab.picked.as_ref().filter(|_| !tab.many()).and_then(|id| {
            let m = tab.library.iter().find(|m| material::id_of(m) == Some(id.as_str()))?;
            Some((id.clone(), material::name_of(m).to_string()))
        });
        let new = Button::new("rd-mat-new", t_("render.mat.new"))
            .size(Size::Row)
            .tab_stop()
            .icon("plus")
            .on_click(move |e, window, cx| mat_library::new_menu(&vp, like.clone(), e.position(), window, cx));

        let chips: Vec<AnyElement> = used.iter().filter_map(|m| self.used_chip(t, tab, m, &used_ids, cx)).collect();
        let none = chips.is_empty().then(|| {
            let key = if tab.usage.is_empty() { "render.mat.noneUsed" } else { "render.mat.noMatch" };
            hint(t, t_(key)).flex_1().min_w_0()
        });
        // One line that scrolls sideways, so the tiles under it stay where they are.
        let strip = div()
            .flex_none()
            .pb(px(S_2))
            .child(part_head(t, format!("{} {}", t_("render.mat.inDocument"), used.len())).px(px(S_3)))
            .child(
                div()
                    .id("rd-mat-used-strip")
                    .debug_selector(|| "rd-mat-used-strip".into())
                    .h(px(USED_H))
                    .flex()
                    .gap(px(S_1))
                    .px(px(S_3))
                    .overflow_x_scroll()
                    .children(chips)
                    .children(none),
            );
        let mut list = div().flex().flex_col();
        if shown.is_empty() {
            let empty = if searched { "render.mat.noMatch" } else { "render.mat.none" };
            list = list.child(hint(t, t_(empty)));
        }
        for (group, of) in &sections {
            list = list.child(mat_groups::header(t, &self.viewport, *group, ids(of).to_vec(), !searched, cx));
            if !open(*group) {
                continue;
            }
            let words =
                |i: usize| of.get(i).and_then(|m| material::finish_in(m, tab.library)).map(|f| finish_words(&f));
            let tile = |(i, m): (usize, &&Value)| self.tile_of(t, tab, m, words(i ^ 1), &order, cx);
            let tiles: Vec<AnyElement> = of.iter().enumerate().filter_map(tile).collect();
            list = list.child(div().grid().grid_cols(2).gap(px(TILE_GAP)).pb(px(TILE_GAP)).children(tiles));
        }
        let pane_state = cx.try_global::<mat_library::Pane>();
        div()
            .debug_selector(|| "rd-mat-library".into())
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .when(!compact::on(), |d| {
                let d = d.bg(t.panel).border_b_1().border_color(t.line);
                // With no material under it the library has the panel to itself.
                match tab.fields() {
                    true => d.h(px(mat_state::library_height(cx))),
                    false => d.flex_1().min_h_0(),
                }
            })
            .child(mat_state::library_top())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(S_1))
                    .px(px(S_3))
                    .pt(px(if compact::on() { 0. } else { S_3 }))
                    .pb(px(S_1))
                    .child(search)
                    .child(new),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .when_some(pane_state, |d, p| d.track_focus(&p.focus))
                    .child(strip)
                    .child(if compact::on() {
                        div().px(px(S_3)).pt(px(S_1)).child(list)
                    } else {
                        faded(
                            t.panel,
                            LIBRARY_FADE,
                            [pane("rd-library")
                                .pt(px(S_1))
                                .pb(px(FADE_H))
                                .when_some(pane_state, |d, p| d.track_scroll(&p.scroll))
                                .child(list)
                                .into_any_element()],
                        )
                    }),
            )
            .into_any_element()
    }

    fn carried(id: &str, m: &Value, color: u32) -> MaterialCarried {
        MaterialCarried { id: id.to_string(), name: material::name_of(m).to_string().into(), color }
    }

    /// `beside` is the finish of the other tile in the row, both take the room of the longer one so their pictures
    /// and names line up.
    fn tile_of(
        &self,
        t: &Theme,
        tab: &Tab,
        m: &Value,
        beside: Option<String>,
        order: &Rc<Vec<String>>,
        cx: &App,
    ) -> Option<AnyElement> {
        let id = material::id_of(m)?.to_string();
        let f = material::finish_in(m, tab.library)?;
        let shown = previews::shown(tab.scope, &id, tab.key_of(&id), cx);
        let on = tab.lit(&id);
        let is_worn = tab.worn.as_deref() == Some(id.as_str());
        let (vp, bodies, faces) = (self.viewport.clone(), tab.target.bodies.clone(), tab.target.faces.clone());
        let (menu_vp, menu_id, order) = (self.viewport.clone(), id.clone(), order.clone());
        let tile_id = SharedString::from(format!("rd-mat-{id}"));
        let (label_name, finish_name) = (format!("{tile_id}-label"), format!("{tile_id}-finish"));
        let finish =
            |said: String| text(t, FS_MICRO).flex_none().px(px(S_1)).w_full().text_color(t.text_mute).child(said);
        let el = tile_frame(t, tile_id.clone(), on)
            .relative()
            .h(px(TILE_H))
            // Note: every tile has one height, so the picture gives up the room a finish of two lines needs.
            .child(picture(shown, f.base_color, PICTURE_R, t).w_full().h(px(TILE_PICTURE)).flex_shrink(1.))
            .child(
                text(t, FS_SMALL)
                    .debug_selector(move || label_name)
                    .flex_none()
                    .px(px(S_1))
                    .w_full()
                    .truncate()
                    .child(material::name_of(m).to_string()),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_start()
                    .overflow_hidden()
                    .child(finish(finish_words(&f)).debug_selector(move || finish_name))
                    .children(beside.map(|said| finish(said).invisible())),
            )
            .when(is_worn, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(S_2))
                        .right(px(S_2))
                        .p(px(S_0))
                        .rounded(px(inner_radius(PICTURE_R, S_1)))
                        .squircle()
                        .bg(t.float_bg_solid)
                        .child(icon("check", 14., t.accent_hot)),
                )
            })
            .on_drag(Self::carried(&id, m, f.base_color), |c, _, _, cx| material_drop::ghost(c, cx))
            .tooltip(crate::ui::tooltip::text(t_("render.mat.tileDrag")))
            .on_mouse_down(MouseButton::Right, move |e, window, cx| {
                cx.stop_propagation();
                mat_library::tile_menu(&menu_vp, &menu_id, e.position, window, cx)
            })
            .on_click(move |e, _, cx| {
                if e.click_count() >= 2 {
                    // The first press made room for the fields, so another tile may be under the second one.
                    let id = mat_library::picks(cx).sole().unwrap_or(&id).to_string();
                    mat_library::set_picks(mat_library::only(&id), cx);
                    apply_picks(&vp, faces.clone(), bodies.clone(), Some(id.clone()), cx);
                } else {
                    mat_library::click(&order, &id, e, cx);
                }
            });
        Some(motion::hover_wash(tile_id, el, tile_wash(t, on)).into_any_element())
    }

    /// A used material: its ball, its name and what wears it.
    fn used_chip(&self, t: &Theme, tab: &Tab, m: &Value, order: &Rc<Vec<String>>, cx: &App) -> Option<AnyElement> {
        let id = material::id_of(m)?.to_string();
        let &(bodies, faces) = tab.usage.get(&id)?;
        let f = material::finish_in(m, tab.library)?;
        let on = tab.lit(&id);
        let shown = previews::shown(tab.scope, &id, tab.key_of(&id), cx);
        let count_name = format!("rd-used-{id}-count");
        let words = div()
            .flex()
            .flex_col()
            .child(text(t, FS_SMALL).max_w(px(USED_NAME_W)).truncate().child(material::name_of(m).to_string()))
            .child(
                text(t, FS_MICRO)
                    .debug_selector(move || count_name)
                    .whitespace_nowrap()
                    .text_color(t.text_mute)
                    .children(counts((bodies, faces))),
            );
        let (menu_vp, menu_id, order) = (self.viewport.clone(), id.clone(), order.clone());
        let row_id = SharedString::from(format!("rd-used-{id}"));
        let name = row_id.to_string();
        let el = div()
            .id(row_id.clone())
            .debug_selector(move || name)
            .h(px(USED_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(S_2))
            .pl(px(S_1))
            .pr(px(S_2))
            .border(px(BORDER))
            .border_color(Rgb::TRANSPARENT)
            .rounded(px(CONTROL_R))
            .squircle()
            .bg(if on { t.accent_tint_2 } else { t.panel_2 })
            .cursor_pointer()
            .child(picture(shown, f.base_color, inner_radius(CONTROL_R, S_1 + BORDER), t).size(px(USED_PICTURE)))
            .child(words)
            .on_drag(Self::carried(&id, m, f.base_color), |c, _, _, cx| material_drop::ghost(c, cx))
            .tooltip(crate::ui::tooltip::text(t_with(
                "render.mat.usedTitle",
                &[("name", material::name_of(m).to_string().into()), ("finish", finish_words(&f).into())],
            )))
            .on_mouse_down(MouseButton::Right, move |e, window, cx| {
                cx.stop_propagation();
                mat_library::tile_menu(&menu_vp, &menu_id, e.position, window, cx)
            })
            .on_click(move |e, _, cx| mat_library::click(&order, &id, e, cx));
        Some(motion::hover_wash(row_id, el, tile_wash(t, on)).into_any_element())
    }
}
