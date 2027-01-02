//! The viewport's right click menus for a body, a face, an edge, a plane and empty space, FundaCAD 1's
//! ui/contextMenus.ts on the shared overlay menu. Every row runs an existing command or an Items or History edit.

#[cfg(test)]
#[path = "body_delete_tests.rs"]
mod delete_tests;
mod sketch;
#[cfg(test)]
#[path = "canvas_menu_tests.rs"]
mod tests;

use std::collections::HashMap;

use fundacad_client::transfer::export::ExportFormat;
use gpui::*;
use serde_json::json;

use super::transfer::logic::face_source;

use super::body_rows;
use super::items::{move_bodies_rows, Act};
use super::render_dock::selected_bodies;
use super::Shell;
use crate::commands::{self, register, Group};
use crate::i18n::{self, tr, Label};
use crate::items::Category;
use crate::overlay::{self, MenuItem, MenuRow};
use crate::selection::{Pick, PickKind};
use crate::viewport::lights::{self, Flag};
use crate::viewport::{
    CanvasClick, CanvasOpen, CanvasTarget, FreeChoice, PickChoice, ProfileExtrude, SketchMenu, Viewport,
};

const WORLD: [&str; 3] = ["XY", "XZ", "YZ"];

pub(super) fn install(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut Context<Shell>) {
    cx.subscribe_in(viewport, window, |this, _, e: &CanvasClick, window, cx| this.canvas_menu(e, window, cx)).detach();
    cx.subscribe_in(viewport, window, |this, _, e: &SketchMenu, window, cx| {
        sketch::open(&this.viewport, e, window, cx)
    })
    .detach();
    cx.subscribe_in(viewport, window, |this, _, e: &PickChoice, window, cx| pick_choice(&this.viewport, e, window, cx))
        .detach();
    cx.subscribe_in(viewport, window, |this, _, e: &FreeChoice, window, cx| free_choice(&this.viewport, e, window, cx))
        .detach();
    cx.subscribe_in(viewport, window, |this, _, e: &CanvasOpen, window, cx| this.canvas_open(&e.id, window, cx))
        .detach();
    cx.subscribe_in(viewport, window, |_, _, _: &ProfileExtrude, window, cx| {
        crate::commands::run("extrude", window, cx)
    })
    .detach();
    let shell = cx.weak_entity();
    let to_all = shell.clone();
    register(cx, "show-all-bodies", Label::Command("command.showAllBodies"), Group::View, move |w, cx| {
        let _ = to_all.update(cx, |s, cx| s.act(Act::ShowAll(Category::Bodies), w, cx));
    });
    let v = viewport.clone();
    register(cx, "select-other", Label::Command("command.selectOther"), Group::View, move |_, cx| {
        v.update(cx, |v, cx| v.offer_other_here(cx))
    });
    let v = viewport.downgrade();
    commands::set_enabled(cx, "select-other", move |cx| {
        v.read_with(cx, |v, _| v.doc().is_some() && v.other_allowed()).unwrap_or(false)
    });
    register(cx, "hide-selected", Label::Key("items.more.hideSelected"), Group::View, move |w, cx| {
        let _ = shell.update(cx, |s, cx| s.hide_selected_bodies(w, cx));
    });
}

impl Shell {
    fn hide_selected_bodies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Edits made while a tool or a sketch is open are not undo steps of their own.
        if self.viewport.read(cx).busy() {
            return;
        }
        let bodies = selected_bodies(&self.viewport.read(cx).selection().picks);
        if bodies.is_empty() {
            overlay::toast(cx, overlay::Toast::info(i18n::t("tool.hide.selectBodies")));
            return;
        }
        let changes = bodies.into_iter().map(|b| (b, false)).collect();
        self.act(Act::Vis(vec![(Category::Bodies, changes, HashMap::new())]), window, cx);
    }
}

/// The menu of which one a pick meant, what a row names lit while the row is.
fn pick_choice(v: &Entity<Viewport>, e: &PickChoice, window: &mut Window, cx: &mut App) {
    let rows = (0..e.rows.len())
        .map(|i| {
            let v = v.clone();
            let (label, pick) = &e.rows[i];
            let item = MenuItem::call(label.clone(), move |window, cx| {
                let add = window.modifiers().shift;
                v.update(cx, |v, cx| v.choose(i, add, cx))
            });
            MenuRow::Item(match pick {
                Pick::Edge { .. } => item.icon("edge"),
                Pick::Face { .. } => item.icon("face"),
                _ => item.icon("body"),
            })
        })
        .collect();
    let lit = v.downgrade();
    overlay::open_menu_lit(
        window,
        cx,
        e.at,
        rows,
        std::rc::Rc::new(move |row, cx| {
            let _ = lit.update(cx, |v, cx| v.light_choice(row, cx));
        }),
    );
}

/// Which parameter a face drag changes, when the size it drags follows an expression of more than one.
fn free_choice(v: &Entity<Viewport>, e: &FreeChoice, window: &mut Window, cx: &mut App) {
    let rows = e
        .names
        .iter()
        .map(|name| {
            let (v, target, name) = (v.clone(), e.target.clone(), name.clone());
            let label = tr!("viewport.push.change", var = name.as_str());
            MenuRow::Item(MenuItem::call(label, move |_, cx| v.update(cx, |v, cx| v.choose_free(&target, &name, cx))))
        })
        .collect();
    overlay::open_menu(window, cx, e.at, rows);
}

/// A command's row, its key hint and greying kept, `picks` selected alone first so the command acts on them.
pub(super) fn command_on(
    cx: &App,
    v: &Entity<Viewport>,
    id: &'static str,
    label: String,
    picks: impl IntoIterator<Item = Pick>,
) -> MenuRow {
    let (v, picks) = (v.clone(), picks.into_iter().collect::<Vec<_>>());
    let mut item = MenuItem::call(label, move |w, cx| {
        if !picks.is_empty() {
            v.update(cx, |v, cx| v.set_selection(picks.clone(), cx));
        }
        commands::run(id, w, cx);
    });
    item.hint = commands::hint(cx, id);
    item.disabled = !commands::enabled(cx, id);
    MenuRow::Item(item)
}

/// Plugin tools with a row of their own, more of them share a submenu. The menu of a body is already taller than the
/// lowest window.
fn plugin_row_limit(kind: PickKind) -> usize {
    if kind == PickKind::Body {
        1
    } else {
        4
    }
}

/// The plugin tools that take `picks`, all of one kind, each selecting exactly those first.
pub(super) fn plugin_rows(cx: &App, v: &Entity<Viewport>, picks: Vec<Pick>) -> Vec<MenuRow> {
    let Some(kind) = picks.first().map(Pick::kind) else { return Vec::new() };
    let offers = crate::plugins::offers::tools_for(cx, &commands::available(cx), kind, picks.len());
    let rows: Vec<MenuRow> =
        offers.into_iter().map(|o| command_on(cx, v, o.id, o.label.to_string(), picks.clone())).collect();
    if rows.len() <= plugin_row_limit(kind) {
        return rows;
    }
    vec![MenuRow::Submenu { label: i18n::t("plugins.command").into(), rows }]
}

/// Body picks for [`plugin_rows`].
pub(super) fn body_picks(bodies: &[String]) -> Vec<Pick> {
    bodies.iter().map(|b| Pick::Body { body: b.clone() }).collect()
}

fn command(cx: &App, id: &str, label: Option<String>) -> MenuRow {
    let item = MenuItem::command(cx, id);
    MenuRow::Item(match label {
        Some(l) => item.label(l),
        None => item,
    })
}

fn repeat_row(cx: &App) -> MenuRow {
    match commands::last(cx) {
        Some(id) => command(cx, id, Some(tr!("ctx.repeat", command = commands::label(cx, id).to_string()))),
        None => MenuRow::Item(MenuItem::call(i18n::t("ctx.repeatNone"), |_, _| {}).disabled(true)),
    }
}

pub(super) fn act(shell: &WeakEntity<Shell>, label: String, act: Act) -> MenuRow {
    let shell = shell.clone();
    MenuRow::Item(MenuItem::call(label, move |w, cx| {
        let act = act.clone();
        let _ = shell.update(cx, |s, cx| s.act(act, w, cx));
    }))
}

fn hide(category: Category, id: &str) -> Act {
    Act::Vis(vec![(category, vec![(id.to_string(), false)], HashMap::new())])
}

/// The selected bodies when `body` is one of them, else `body` alone.
fn with_picked(v: &Entity<Viewport>, body: &str, cx: &App) -> Vec<String> {
    let picks = v.read(cx).selection().picks.iter();
    let picked: Vec<String> =
        picks.filter_map(|p| if let Pick::Body { body } = p { Some(body.clone()) } else { None }).collect();
    if picked.iter().any(|b| b == body) {
        picked
    } else {
        vec![body.to_string()]
    }
}

/// The render flag toggles for the selected bodies, or for `body` alone when it is not selected.
fn flag_rows(v: &Entity<Viewport>, body: &str, cx: &App) -> Vec<MenuRow> {
    let bodies = with_picked(v, body, cx);
    Flag::ALL
        .into_iter()
        .map(|flag| {
            let on = flag_on(v.read(cx).doc(), &bodies, flag);
            let (v, bodies) = (v.clone(), bodies.clone());
            let mut item = MenuItem::call(i18n::t(flag_label(flag)), move |_, cx| {
                let bodies = bodies.clone();
                v.update(cx, |v, cx| {
                    let edited = v.edit_step(
                        None,
                        None,
                        move |d| {
                            lights::set_flag(d, &bodies, flag, !on);
                            Ok(())
                        },
                        cx,
                    );
                    if let Err(e) = edited {
                        log::warn!("render flag not set: {e}");
                    }
                });
            });
            item.checked = Some(on);
            MenuRow::Item(item)
        })
        .collect()
}

pub(super) fn flag_label(flag: Flag) -> &'static str {
    match flag {
        Flag::CastShadow => "ctx.body.castShadow",
        Flag::ReceiveShadow => "ctx.body.receiveShadow",
        Flag::Camera => "ctx.body.camera",
        Flag::Holdout => "ctx.body.holdout",
    }
}

/// A flag reads on only when every body has it on.
pub(super) fn flag_on(doc: Option<&fundacad_client::Doc>, bodies: &[String], flag: Flag) -> bool {
    bodies.iter().all(|b| lights::flags_of(doc, b).get(flag))
}

/// Drops separators at either end and doubled ones, left behind where a section has no rows.
pub fn tidy(rows: Vec<MenuRow>) -> Vec<MenuRow> {
    let mut out: Vec<MenuRow> = Vec::new();
    for row in rows {
        let gap = matches!(row, MenuRow::Separator);
        if gap && out.last().is_none_or(|r| matches!(r, MenuRow::Separator)) {
            continue;
        }
        out.push(row);
    }
    if matches!(out.last(), Some(MenuRow::Separator)) {
        out.pop();
    }
    out
}

impl Shell {
    fn canvas_menu(&mut self, e: &CanvasClick, window: &mut Window, cx: &mut Context<Self>) {
        let rows = match &e.target {
            CanvasTarget::Plane(id) => self.plane_menu(id, cx),
            CanvasTarget::Body(body) => self.body_menu(body, e.at, cx),
            CanvasTarget::Face(pick) => self.face_menu(pick, e.at, cx),
            CanvasTarget::Edge(pick) => self.edge_menu(pick, e.at, cx),
            CanvasTarget::Empty => self.empty_menu(cx),
        };
        overlay::open_menu(window, cx, e.at, tidy(rows));
    }

    fn plane_menu(&mut self, id: &str, cx: &mut Context<Self>) -> Vec<MenuRow> {
        let v = self.viewport.clone();
        let pick = Pick::Plane { id: id.to_string() };
        v.update(cx, |v, cx| v.set_selection(vec![pick.clone()], cx));
        let world = WORLD.contains(&id);
        let shell = cx.weak_entity();
        let mut rows = vec![command_on(cx, &v, "split", i18n::t("items.plane.cutAll"), Some(pick.clone()))];
        if world {
            let (v2, plane) = (v.clone(), id.to_string());
            rows.push(MenuRow::Item(MenuItem::call(i18n::t("ctx.plane.sketch"), move |_, cx| {
                v2.update(cx, |v, cx| v.new_sketch(json!(plane.clone()), cx));
            })));
        }
        rows.push(command_on(cx, &v, "offset-plane", i18n::t("ctx.plane.offset"), Some(pick)));
        rows.push(MenuRow::Separator);
        rows.push(act(&shell, i18n::t("ctx.plane.hide"), hide(Category::Planes, id)));
        if !world {
            let id = id.to_string();
            rows.push(MenuRow::Item(MenuItem::call(i18n::t("ctx.plane.delete"), move |w, cx| {
                let _ = shell.update(cx, |s, cx| s.ask_delete_rows(vec![id.clone()], w, cx));
            })));
        }
        rows
    }

    fn edge_menu(&mut self, pick: &Pick, at: Point<Pixels>, cx: &mut Context<Self>) -> Vec<MenuRow> {
        let v = self.viewport.clone();
        let p = || Some(pick.clone());
        let mut rows = vec![
            command_on(cx, &v, "fillet", i18n::t("tool.fillet"), p()),
            command_on(cx, &v, "chamfer", i18n::t("tool.chamfer"), p()),
            command_on(cx, &v, "plane-normal-edge", i18n::t("ctx.edge.planeNormal"), p()),
            command_on(cx, &v, "plane-angle", i18n::t("ctx.edge.planeAngle"), p()),
        ];
        rows.extend(plugin_rows(cx, &v, vec![pick.clone()]));
        rows.push(MenuRow::Separator);
        rows.push(self.measure_row(at, true, cx));
        rows.push(self.other_row(at, cx));
        rows
    }

    fn face_menu(&mut self, pick: &Pick, at: Point<Pixels>, cx: &mut Context<Self>) -> Vec<MenuRow> {
        let v = self.viewport.clone();
        let flat = v.read(cx).flat_face(pick);
        let p = || Some(pick.clone());
        let sketch = {
            let (v, pick) = (v.clone(), pick.clone());
            let mut item = MenuItem::call(i18n::t("ctx.face.sketch"), move |_, cx| {
                v.update(cx, |v, cx| {
                    v.set_selection(vec![pick.clone()], cx);
                    v.sketch_on_selection(cx);
                })
            });
            item.hint = commands::hint(cx, "sketch");
            MenuRow::Item(item.disabled(!flat))
        };
        let mut rows = vec![
            command_on(cx, &v, "presspull", i18n::t("ctx.face.pressPull"), p()),
            sketch,
            self.measure_row(at, false, cx),
        ];
        rows.extend(plugin_rows(cx, &v, vec![pick.clone()]));
        rows.push(MenuRow::Separator);
        rows.push(self.other_row(at, cx));
        let select = |key: &str, run: fn(&mut Viewport, &Pick, &mut Context<Viewport>)| {
            let (v, pick) = (v.clone(), pick.clone());
            MenuRow::Item(MenuItem::call(i18n::t(key), move |_, cx| v.update(cx, |v, cx| run(v, &pick, cx))))
        };
        rows.push(select("ctx.face.coplanar", Viewport::select_coplanar));
        // FundaCAD 1 adds this row once the engine names a run of two or more, here a lone round face selects itself.
        if !flat {
            rows.push(select("ctx.face.tangent", Viewport::select_tangent));
        }
        let offset = command_on(cx, &v, "offset-plane", i18n::t("ctx.face.offsetPlane"), p());
        rows.push(match offset {
            MenuRow::Item(i) => MenuRow::Item(i.disabled(!flat)),
            other => other,
        });
        if !flat {
            rows.push(command_on(cx, &v, "axis-cylinder", i18n::t("ctx.face.axis"), p()));
        }
        rows.push(MenuRow::Separator);
        let Pick::Face { body, face, .. } = pick else { return rows };
        let body_name = self.source.as_ref().and_then(|d| crate::items::user_body_name(d, body)).or_else(|| {
            v.read(cx).bodies().iter().find(|b| b.id == *body).map(|b| b.name.clone()).filter(|n| !n.is_empty())
        });
        let source = face_source(pick, flat, body_name.as_deref());
        let shell = cx.weak_entity();
        for (key, format) in [("ctx.face.exportDxf", ExportFormat::Dxf), ("ctx.face.exportSvg", ExportFormat::Svg)] {
            let (shell, src) = (shell.clone(), source.clone());
            let item = MenuItem::call(i18n::t(key), move |window, cx| {
                let Some(src) = src.clone() else { return };
                let _ = shell.update(cx, |s, cx| s.open_export_with(Some((src, format)), window, cx));
            });
            rows.push(MenuRow::Item(item.disabled(source.is_none())));
        }
        rows.push(MenuRow::Separator);
        let owner = v
            .read(cx)
            .bodies()
            .iter()
            .find(|b| b.id == *body)
            .and_then(|b| b.face_owners.get(*face as usize).cloned().flatten());
        if let Some(owner) =
            owner.filter(|o| self.source.as_ref().is_some_and(|d| crate::tools::feature(d, o).is_some()))
        {
            let doc = self.source.clone().unwrap_or_default();
            let name = crate::timeline::labels::name_of(&doc, &owner);
            let shell = cx.weak_entity();
            rows.push(MenuRow::Item(MenuItem::call(tr!("ctx.face.edit", feature = name), move |_, cx| {
                let _ = shell.update(cx, |s, cx| s.open_feature(&owner, cx));
            })));
        }
        let shell = cx.weak_entity();
        rows.push(act(&shell, i18n::t("ctx.hideBody"), hide(Category::Bodies, body)));
        rows.push(act(&shell, i18n::t("ctx.isolateBody"), Act::ShowOnly(Category::Bodies, vec![body.clone()])));
        rows.push(self.delete_bodies_row(body, cx));
        rows.push(MenuRow::Separator);
        let target = v.read(cx).whole_faces(std::slice::from_ref(pick));
        rows.push(MenuRow::Item(MenuItem::call(i18n::t("ctx.face.delete"), move |_, cx| {
            let target = target.clone();
            v.update(cx, |v, cx| {
                if v.edit(move |d| crate::tools::delete_faces(d, &target), cx).is_ok() {
                    v.clear_selection(cx);
                }
            })
        })));
        rows
    }

    fn body_menu(&mut self, body: &str, at: Point<Pixels>, cx: &mut Context<Self>) -> Vec<MenuRow> {
        let v = self.viewport.clone();
        let pick = Pick::Body { body: body.to_string() };
        if !v.read(cx).selection().has(&pick) {
            v.update(cx, |v, cx| v.set_selection(vec![pick], cx));
        }
        let shell = cx.weak_entity();
        let mut rows = vec![
            command_on(cx, &v, "move", i18n::t("tool.move"), None),
            command_on(cx, &v, "fillet", i18n::t("ctx.body.fillet"), None),
            command_on(cx, &v, "chamfer", i18n::t("ctx.body.chamfer"), None),
        ];
        for op in ["union", "subtract", "intersect"] {
            let id = match op {
                "union" => "boolean-union",
                "subtract" => "boolean-subtract",
                _ => "boolean-intersect",
            };
            rows.push(command_on(cx, &v, id, tr!("ctx.body.boolean", op = op), None));
        }
        rows.push(command_on(cx, &v, "separate", i18n::t("tool.separate"), None));
        rows.push(command_on(cx, &v, "properties", i18n::t("tool.properties"), None));
        let bodies = with_picked(&v, body, cx);
        rows.extend(plugin_rows(cx, &v, body_picks(&bodies)));
        rows.push(MenuRow::Separator);
        rows.push(self.other_row(at, cx));
        rows.push(MenuRow::Separator);
        rows.extend(flag_rows(&v, body, cx));
        rows.push(MenuRow::Separator);
        if let Some(doc) = &self.source {
            let filed = |to: Option<&str>| crate::items::all_filed_in(doc, &bodies, to);
            rows.push(move_bodies_rows(&shell, &self.elements(), &bodies, filed));
        }
        rows.push(body_rows::materials(&v, &bodies, at, cx));
        rows.extend(body_rows::import_colors(&v, &bodies, cx));
        rows.push(MenuRow::Separator);
        rows.push(act(&shell, i18n::t("ctx.hideBody"), hide(Category::Bodies, body)));
        rows.push(act(&shell, i18n::t("ctx.isolateBody"), Act::ShowOnly(Category::Bodies, vec![body.to_string()])));
        rows.push(command(cx, "show-all-bodies", None));
        rows.push(MenuRow::Separator);
        let id = body.to_string();
        let renamer = shell.clone();
        rows.push(MenuRow::Item(MenuItem::call(i18n::t("ctx.body.rename"), move |w, cx| {
            let id = id.clone();
            let _ = renamer.update(cx, |s, cx| {
                s.items_tab = 0;
                s.view_ctl.show_items();
                s.reveal_body(&id, cx);
                s.act(Act::Rename(format!("b:{id}")), w, cx)
            });
        })));
        if let Some(doc) = self.source.clone() {
            let owners: Vec<String> = {
                let mut owners: Vec<String> = Vec::new();
                for b in v.read(cx).bodies().iter().filter(|b| b.id == body) {
                    for o in b.face_owners.iter().flatten() {
                        if !owners.contains(o) {
                            owners.push(o.clone());
                        }
                    }
                }
                owners
            };
            for row in crate::plugins::body_menu(cx, &doc, &owners) {
                let run = row.run.clone();
                rows.push(MenuRow::Item(MenuItem::call(row.label, move |w, cx| run(w, cx))));
            }
        }
        rows.push(MenuRow::Separator);
        let (copied, viewport) = (body.to_string(), v.clone());
        rows.push(MenuRow::Item(MenuItem::call(i18n::t("ctx.body.duplicate"), move |_, cx| {
            let copied = copied.clone();
            viewport.update(cx, |v, cx| v.edit(move |d| crate::tools::duplicate_body(d, &copied).map(drop), cx)).ok();
        })));
        rows.push(self.delete_bodies_row(body, cx));
        rows
    }

    /// Delete body for the picked bodies when `body` is one of them, else for `body` alone, as the Delete key does.
    fn delete_bodies_row(&self, body: &str, cx: &mut Context<Self>) -> MenuRow {
        let mut bodies = selected_bodies(&self.viewport.read(cx).selection().picks);
        if !bodies.iter().any(|b| b == body) {
            bodies = vec![body.to_string()];
        }
        let label = tr!("ctx.body.delete", n = bodies.len());
        let keys: Vec<String> = bodies.iter().map(|b| format!("b:{b}")).collect();
        let shell = cx.weak_entity();
        MenuRow::Item(MenuItem::call(label, move |_, cx| {
            let keys = keys.clone();
            let _ = shell.update(cx, |s, cx| s.delete_rows_of_items(keys, vec![], vec![], cx));
        }))
    }

    fn empty_menu(&mut self, cx: &mut Context<Self>) -> Vec<MenuRow> {
        let look = ["iso", "top", "bottom", "front", "back", "left", "right"];
        let look = look.into_iter().map(|id| command(cx, id, None)).collect();
        let step = |undo| self.viewport.read(cx).step_text(undo);
        let (undo, redo) = (step(true), step(false));
        vec![
            repeat_row(cx),
            MenuRow::Separator,
            command(cx, "fit", Some(i18n::t("ctx.fit"))),
            MenuRow::Submenu { label: i18n::t("ctx.look").into(), rows: look },
            command(cx, "show-all-bodies", None),
            MenuRow::Separator,
            command(cx, "undo", Some(undo)),
            command(cx, "redo", Some(redo)),
        ]
    }

    fn other_row(&self, at: Point<Pixels>, cx: &App) -> MenuRow {
        let v = self.viewport.clone();
        let mut item = MenuItem::call(i18n::t("command.selectOther"), move |_, cx| {
            v.update(cx, |v, cx| v.offer_other(at, cx));
        });
        item.hint = commands::hint(cx, "select-other");
        MenuRow::Item(item)
    }

    fn measure_row(&self, at: Point<Pixels>, edge: bool, cx: &App) -> MenuRow {
        let v = self.viewport.clone();
        let mut item = MenuItem::call(i18n::t("ctx.measureFrom"), move |_, cx| {
            v.update(cx, |v, cx| v.measure_from(at, edge, cx));
        });
        item.hint = commands::hint(cx, "measure");
        MenuRow::Item(item)
    }

    /// Picks the feature's History step alone and scrolls to it, which shows its values for editing.
    pub(super) fn open_feature(&mut self, id: &str, cx: &mut Context<Self>) {
        self.pick_opened(id.to_owned(), cx);
        cx.notify();
    }
}
