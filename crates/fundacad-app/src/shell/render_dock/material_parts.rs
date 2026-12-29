//! A material made of others: the Library material node's menu, and the panel rows of a mix's two sides.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::{json, Value};

use super::materials::mat_fields::icon_button;
use super::materials::mat_library;
use super::materials::mat_tiles::picture;
use super::previews::Shown;
use super::{chip, shader_editor, CONTROL_R};
use crate::i18n::{t as t_, tr};
use crate::motion::Transition;
use crate::overlay::{self, MenuItem, MenuRow, Toast};
use crate::theme::*;
use crate::viewport::material::{self, Finish};
use crate::viewport::shader_graph::{self, layout, Graph, Node, LIBRARY, MIX_MATERIALS, PRINCIPLED};
use crate::viewport::shader_program::blend::{self, Whole};
use crate::viewport::Viewport;

#[cfg(test)]
#[path = "material_parts_tests.rs"]
mod tests;

/// The most rows of a menu that has no scrolling.
const ROWS: usize = 12;
/// The side of a part's picture.
const PICTURE: f32 = 2. * S_6;

/// What the Library material node's row shows: the name, whether it warns, and the note its tooltip holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameRow {
    pub text: String,
    pub warns: bool,
    pub note: Option<String>,
}

pub fn name_row(n: &Node, lib: &[Value]) -> NameRow {
    let Some(id) = n.text("material").filter(|id| !id.is_empty()) else {
        return NameRow { text: t_("shader.picture.choose"), warns: false, note: None };
    };
    let held = lib.iter().any(|m| material::id_of(m) == Some(id));
    match blend::brought(n, lib) {
        Some(m) => {
            let name = material::name_of(&m).to_string();
            let gone = !held && n.params.get("last").is_some_and(Value::is_object);
            NameRow { note: gone.then(|| tr!("shader.material.gone", name = name.clone())), text: name, warns: gone }
        }
        None => NameRow { text: id.to_string(), warns: true, note: Some(tr!("shader.material.missing", name = id)) },
    }
}

/// A menu of the library's materials other than `material`, `choose` run with the one picked. One that is made with
/// `material` is refused with the reason.
pub fn menu(
    vp: &Entity<Viewport>,
    material: &str,
    at: Point<Pixels>,
    choose: impl Fn(&str, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let choose = std::rc::Rc::new(choose);
    let library = material::library(vp.read(cx).doc());
    let mut others: Vec<(String, String)> = library
        .iter()
        .filter_map(|m| Some((material::name_of(m).to_string(), material::id_of(m)?.to_string())))
        .filter(|(_, id)| id != material)
        .collect();
    others.sort_by_key(|(name, _)| name.to_lowercase());
    let row = |(name, id): &(String, String)| {
        let (vp, own, id, choose, shown) = (vp.clone(), material.to_string(), id.clone(), choose.clone(), name.clone());
        MenuRow::Item(MenuItem::call(name.clone(), move |_, cx| {
            if vp.read(cx).doc().is_some_and(|d| shader_graph::loops(d, &own, &id)) {
                return overlay::toast(cx, Toast::error(tr!("shader.material.loop", name = shown.clone())));
            }
            choose(&id, cx);
        }))
    };
    let rows = if others.len() <= ROWS {
        others.iter().map(row).collect()
    } else {
        let part = |c: &[(String, String)]| MenuRow::Submenu {
            label: format!("{} … {}", c[0].0, c[c.len() - 1].0).into(),
            rows: c.iter().map(row).collect(),
        };
        others.chunks(ROWS).map(part).collect()
    };
    overlay::open_menu(window, cx, at, rows);
}

/// Asks which material the node brings in.
pub fn choose(vp: &Entity<Viewport>, material: &str, node: &str, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let (v, own, node) = (vp.clone(), material.to_string(), node.to_string());
    let put = move |id: &str, cx: &mut App| {
        shader_editor::set_param(&v, &own, &node, "material", json!(id), cx);
        v.update(cx, |v, _| v.close_step());
    };
    menu(vp, material, at, put, window, cx);
}

/// Mixes `other` over what the graph shows now, half of each.
pub fn mix_in(g: &mut Graph, other: &str) -> Result<(), String> {
    let out = g.output.clone();
    let (x, y) = g.node(&out).ok_or("no output")?.pos;
    let had = g.node(&out).and_then(|o| o.links.get("surface")).cloned();
    let mix = g.add(MIX_MATERIALS, (x, y)).ok_or("no such node")?;
    let library = g.add(LIBRARY, (x, y)).ok_or("no such node")?;
    g.set_param(&library, "material", json!(other));
    let fail = |e| format!("{e:?}");
    if let Some(had) = had {
        g.link(&had, &mix, "a").map_err(fail)?;
    }
    g.link(&library, &mix, "b").map_err(fail)?;
    g.link(&mix, &out, "surface").map_err(fail)?;
    let at = if g.frames.is_empty() {
        g.arranged()
    } else {
        // Laid out anew, a group's nodes would end up far apart.
        let step = layout::NODE_W + layout::COL_GAP;
        let low = g.nodes.iter().map(layout::rect).map(|r| r.1 + r.3).fold(y, f32::max);
        vec![(out, (x + step, y)), (mix, (x, y)), (library, (x - step, low + layout::ROW_GAP))]
    };
    g.place(&at);
    Ok(())
}

/// A chip with an icon before its label.
fn action(t: &Theme, id: String, icon: &'static str, label: String) -> Transition<Stateful<Div>> {
    let ink = t.text_dim;
    // The chip puts its label in first, so the row runs backwards.
    chip(t, SharedString::from(id.clone()), label, false, true).map(|c| c.debug_selector(move || id)).map(|c| {
        c.flex().flex_none().flex_row_reverse().items_center().gap(px(S_1)).child(crate::ui::icon(icon, S_3, ink))
    })
}

/// The panel's way to a mix: a menu of the library's materials.
pub(super) fn mix_chip(t: &Theme, vp: &Entity<Viewport>, id: &str) -> impl IntoElement {
    let (vp, id) = (vp.clone(), id.to_string());
    icon_button(t, "rd-mat-mix", "node-mix", false, t_("render.mat.mixWith")).on_click(move |e, window, cx| {
        let (v, own) = (vp.clone(), id.clone());
        let mix = move |other: &str, cx: &mut App| {
            let (own, other) = (own.clone(), other.to_string());
            let edited = v.update(cx, |v, cx| {
                let write = move |d: &mut material::Doc| {
                    let mut g = shader_graph::of_doc(Some(d), &own).ok_or("the material is gone")?;
                    mix_in(&mut g, &other)?;
                    material::set_graph(d, &own, g.stored())
                };
                v.edit_step(None, Some(t_("shader.node.mixmaterials")), write, cx)
            });
            if let Err(e) = edited {
                log::warn!("materials: not mixed: {e}");
            }
        };
        menu(&vp, &id, e.position(), mix, window, cx);
    })
}

/// The node that gives the material's surface when it is a mix or another material, not the Material node itself.
pub fn made_of(g: &Graph) -> Option<&Node> {
    let n = g.source_node(g.through(g.node(&g.output)?.links.get("surface")?)?)?;
    (!n.muted && (n.kind == MIX_MATERIALS || n.kind == LIBRARY)).then_some(n)
}

/// Whether the surface takes the Material node, so its fields still draw.
pub fn uses_own(g: &Graph) -> bool {
    let mut seen = vec![];
    let mut next: Vec<String> = g.node(&g.output).and_then(|o| o.links.get("surface")).into_iter().cloned().collect();
    while let Some(from) = next.pop() {
        let Some(n) = g.through(&from).and_then(|from| g.source_node(from)).filter(|n| !seen.contains(&n.id)) else {
            continue;
        };
        if n.kind == PRINCIPLED {
            return true;
        }
        seen.push(n.id.clone());
        if n.kind == MIX_MATERIALS {
            next.extend(["a", "b"].iter().filter_map(|k| n.links.get(*k).cloned()));
        }
    }
    false
}

/// One side of a mix: the input's key, its node and how it looks.
pub struct Side {
    pub key: &'static str,
    pub node: Node,
    pub look: Finish,
}

/// The sides the panel lists: A and B of a mix, or the one material the surface is.
pub fn sides(material: &str, g: &Graph, own: &Finish, lib: &[Value]) -> Vec<Side> {
    let Some(top) = made_of(g) else { return vec![] };
    let whole = Whole::new(material, g, own, lib);
    let side =
        |key: &'static str, from: &str| Some(Side { key, node: g.source_node(from)?.clone(), look: whole.look(from)? });
    if top.kind == LIBRARY {
        return side("surface", &top.id).into_iter().collect();
    }
    ["a", "b"].iter().filter_map(|k| side(k, g.through(top.links.get(*k)?)?)).collect()
}

/// The name the previews keep a side's picture under.
pub fn side_id(material: &str, key: &str) -> String {
    format!("{material}#{key}")
}

/// A side's row: its picture and name, a click going into it. A library material opens in its own place, the
/// others in the node editor.
pub(super) fn side_row(
    t: &Theme,
    vp: &Entity<Viewport>,
    material: &str,
    side: &Side,
    lib: &[Value],
    shown: Shown<Arc<RenderImage>>,
) -> AnyElement {
    let (id, node) = (material.to_string(), side.node.id.clone());
    let library = side.node.kind == LIBRARY;
    let row = library.then(|| name_row(&side.node, lib));
    let warns = row.as_ref().is_some_and(|r| r.warns);
    let name = row.as_ref().map_or_else(|| shader_editor::node_name(&side.node.kind), |r| r.text.clone());
    let into = side.node.text("material").filter(|m| lib.iter().any(|x| material::id_of(x) == Some(*m)));
    let into = into.filter(|_| library).map(str::to_string);
    let ink = if warns { t.warn } else { t.text };
    let key = side.key;
    let open =
        action(t, format!("rd-part-open-{key}"), "open", t_("shader.material.open")).on_click(move |_, _, cx| {
            match &into {
                Some(other) => {
                    mat_library::set_picks(mat_library::only(other), cx);
                    cx.refresh_windows();
                }
                None => shader_editor::open(id.clone(), cx),
            }
        });
    let change = library.then(|| {
        let (vp, id) = (vp.clone(), material.to_string());
        action(t, format!("rd-part-change-{key}"), "material", t_("shader.picture.choose"))
            .on_click(move |e, window, cx| choose(&vp, &id, &node, e.position(), window, cx))
    });
    let title = crate::ui::text(t, FS_SMALL)
        .debug_selector(move || format!("rd-part-name-{key}"))
        .flex_1()
        .min_w_0()
        .truncate()
        .text_color(ink)
        .child(name);
    let title = div().flex().items_center().gap(px(S_1)).child(title);
    let title = title.children(warns.then(|| crate::ui::icon("warning", S_4, t.warn)));
    let ways = div().flex().gap(px(S_1)).children(change).child(open);
    div()
        .id(SharedString::from(format!("rd-part-{key}")))
        .flex()
        .items_center()
        .gap(px(S_2))
        .mb(px(S_1))
        .child(crate::ui::text(t, FS_SMALL).text_color(t.text_mute).child(shader_editor::input_label(key)))
        .child(picture(shown, side.look.base_color, CONTROL_R, t).size(px(PICTURE)))
        .child(div().flex().flex_col().flex_1().min_w_0().gap(px(S_1)).child(title).child(ways))
        .when_some(row.and_then(|r| r.note), |d, note| d.tooltip(crate::ui::tooltip::text(note)))
        .into_any_element()
}
