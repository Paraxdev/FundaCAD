//! The Export dialog and the export it sends.

use std::path::{Path, PathBuf};

use fundacad_client::transfer::export::{
    clamp_tolerance, export_dir_of, export_fields, export_file_name, export_warnings, scope_from_selection,
    written_paths, BodyScope, Colors, ExportFormat, ExportSettings, ExportStart, FlatSource, NamedBody, Refinement,
    TreeGroup, FORMATS, UNITS,
};
use fundacad_client::Refused;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputState};
use serde_json::{json, Value};

use super::logic::{flat_sources, scope_choices, stamp_now, typed_number, with_ext, with_preset, written_summary};
use super::modal::{button, choice, note, row};
use super::{picker, prefs, Modal, Shell};
use crate::i18n::{self, tr};
use crate::items;
use crate::overlay::{self, Toast};
use crate::shell::render_dock::selected_bodies;
use crate::theme::{Theme, FS_SMALL};

pub(super) struct ExportDialog {
    settings: ExportSettings,
    before: ExportSettings,
    pub(super) start: ExportStart,
    pub(super) scope: BodyScope,
    sources: Vec<FlatSource>,
    source: usize,
    tolerance: Entity<InputState>,
    surface: Entity<InputState>,
    normal: Entity<InputState>,
    edge: Entity<InputState>,
}

fn number(v: f64) -> String {
    i18n::show_stored(&format!("{v}"), i18n::decimal_mark())
}

fn typed(input: &Entity<InputState>, cx: &App) -> Result<Option<f64>, String> {
    typed_number(&input.read(cx).value(), i18n::decimal_mark())
}

impl ExportDialog {
    /// Takes the typed numbers, keeping the earlier value for text that is no number. Returns the first ambiguous one.
    fn read_inputs(&mut self, cx: &App) -> Result<(), String> {
        let mut problem = None;
        let mut read = |input: &Entity<InputState>| {
            typed(input, cx).unwrap_or_else(|why| {
                problem.get_or_insert(why);
                None
            })
        };
        if self.settings.show_advanced {
            if let Some(v) = read(&self.surface) {
                self.settings.set_faceting(v, |f| &mut f.surface_deviation);
            }
            if let Some(v) = read(&self.normal) {
                self.settings.set_faceting(v, |f| &mut f.normal_deviation);
            }
            if let Some(v) = read(&self.edge) {
                self.settings.set_faceting(v, |f| &mut f.max_edge_length);
            }
        }
        if let Some(v) = read(&self.tolerance) {
            self.settings.tolerance = clamp_tolerance(v);
        }
        problem.map_or(Ok(()), Err)
    }

    #[cfg(test)]
    pub(super) fn pick_format(&mut self, format: ExportFormat) {
        self.settings.format = format;
    }

    #[cfg(test)]
    pub(super) fn show_advanced(&mut self) {
        self.settings.show_advanced = true;
    }

    #[cfg(test)]
    pub(super) fn focus_deviation(&self, window: &mut Window, cx: &mut App) {
        self.surface.update(cx, |i, cx| i.focus(window, cx));
    }

    /// A drawing needs something to draw.
    pub(super) fn ready(&self) -> bool {
        !self.settings.format.is_flat() || self.flat().is_some()
    }

    fn flat(&self) -> Option<&FlatSource> {
        self.sources.get(self.source)
    }
}

impl Shell {
    pub(super) fn open_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_export_with(None, window, cx);
    }

    /// Opens Export on one flat source in a flat format, as a face's right click menu does.
    pub(in crate::shell) fn open_export_with(
        &mut self,
        preset: Option<(FlatSource, ExportFormat)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.transfer_link(cx).is_none() {
            return;
        }
        let (preset, format) = preset.unzip();
        let sketches = self.viewport.read(cx).doc().map(flat_sources).unwrap_or_default();
        let sources = with_preset(sketches, preset);
        let before = prefs().export.clone();
        let mut settings = before.clone();
        // The saved default keeps the format the user last chose, not the one the menu preset.
        if let Some(format) = format {
            settings.format = format;
        }
        let start = self.export_start(cx);
        let input = |v: f64, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).default_value(number(v)))
        };
        let f = settings.faceting;
        let dialog = ExportDialog {
            tolerance: input(settings.tolerance, window, cx),
            surface: input(f.surface_deviation, window, cx),
            normal: input(f.normal_deviation, window, cx),
            edge: input(f.max_edge_length, window, cx),
            before,
            settings,
            scope: start.scope.clone(),
            start,
            sources,
            source: 0,
        };
        self.open_modal(Modal::Export(Box::new(dialog)), window, cx);
    }

    /// Where Export starts from the bodies selected in the view, named as the Items list names them.
    fn export_start(&self, cx: &App) -> ExportStart {
        let v = self.viewport.read(cx);
        let selected = selected_bodies(&v.selection().picks);
        let empty = fundacad_client::Doc::new();
        let doc = v.doc().unwrap_or(&empty);
        let bodies = items::body_list(doc, &self.built(cx));
        let labels = items::body_labels(&bodies, |id| items::user_body_name(doc, id));
        let named: Vec<NamedBody<'_>> =
            bodies.iter().map(|b| NamedBody { id: &b.id, name: labels.get(&b.id).map_or(&b.name, |l| l) }).collect();
        let tree =
            items::body_tree(&bodies, &items::import_trees(doc), &items::elements_of(doc), &items::body_elements(doc));
        let folders: Vec<TreeGroup> = tree.groups.iter().map(export_group).collect();
        scope_from_selection(&selected, &named, &folders, &self.doc.name)
    }

    fn edit_export(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut ExportDialog)) {
        if let Some(Modal::Export(d)) = &mut self.transfer.modal {
            f(d);
            cx.notify();
        }
    }

    fn pick_refinement(&mut self, r: Refinement, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Modal::Export(d)) = &mut self.transfer.modal else { return };
        let _ = d.read_inputs(cx);
        d.settings.pick_refinement(r);
        let f = d.settings.faceting;
        for (input, v) in
            [(&d.surface, f.surface_deviation), (&d.normal, f.normal_deviation), (&d.edge, f.max_edge_length)]
        {
            input.update(cx, |i, cx| i.set_value(number(v), window, cx));
        }
        cx.notify();
    }

    pub(super) fn export_view(&self, d: &ExportDialog, t: &Theme, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let s = &d.settings;
        let has_sources = !d.sources.is_empty();
        let formats =
            FORMATS.iter().map(|info| {
                let format = info.format;
                let enabled = has_sources || !format.is_flat();
                let label = match format {
                    ExportFormat::ThreeMfProject => tr!("export.format3mfProject"),
                    _ => info.value.to_uppercase(),
                };
                choice(t, ("export-format", format as usize), label, s.format == format, enabled).when(enabled, |c| {
                    c.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.edit_export(cx, |d| d.settings.format = format)
                    }))
                })
            });
        let mut body = div().flex().flex_col().gap(px(8.)).child(row(
            t,
            tr!("export.format"),
            div().flex().flex_wrap().gap(px(4.)).children(formats),
        ));
        if !has_sources {
            body = body.child(note(t, tr!("export.flatNeedsSketch")));
        }
        if s.format.is_flat() {
            let source_title = match d.flat() {
                Some(FlatSource::Face { .. }) => tr!("export.draws"),
                _ => tr!("tool.sketch"),
            };
            let sources = d.sources.iter().enumerate().map(|(i, src)| {
                choice(t, ("export-source", i), src.label().to_owned(), d.source == i, true)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_export(cx, |d| d.source = i)))
            });
            body = body.child(row(t, source_title, div().flex().flex_wrap().gap(px(4.)).children(sources))).child(row(
                t,
                tr!("export.tolerance"),
                field(t, &d.tolerance, "mm"),
            ));
        } else {
            let scopes = scope_choices(&d.start).into_iter().enumerate().map(|(i, (scope, label))| {
                let on = d.scope == scope;
                choice(t, ("export-scope", i), label, on, true).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        let scope = scope.clone();
                        this.edit_export(cx, |d| d.scope = scope)
                    },
                ))
            });
            body = body.child(row(t, tr!("export.bodies"), div().flex().flex_wrap().gap(px(4.)).children(scopes)));
        }
        if s.format.takes_unit() {
            let units = UNITS.iter().map(|u| {
                let u: &'static str = u;
                choice(t, SharedString::from(format!("export-unit-{u}")), u, s.unit == u, true).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_export(cx, |d| d.settings.unit = u)),
                )
            });
            body = body.child(row(t, tr!("export.unit"), div().flex().gap(px(4.)).children(units)));
        }
        if s.format == ExportFormat::Stl {
            let enc = [(true, tr!("export.binary")), (false, "ASCII".to_owned())].map(|(binary, label)| {
                choice(t, ("export-binary", usize::from(binary)), label, s.binary == binary, true).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.edit_export(cx, |d| d.settings.binary = binary)
                    }),
                )
            });
            body = body.child(row(t, tr!("export.encoding"), div().flex().gap(px(4.)).children(enc)));
        }
        if s.format.is_mesh() {
            let presets = [Refinement::Low, Refinement::Medium, Refinement::High, Refinement::Custom].map(|r| {
                let label = match r {
                    Refinement::Low => tr!("export.refinement.low"),
                    Refinement::Medium => tr!("export.refinement.medium"),
                    Refinement::High => tr!("export.refinement.high"),
                    Refinement::Custom => tr!("export.refinement.custom"),
                };
                choice(t, ("export-refine", r as usize), label, s.refinement == r, true)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.pick_refinement(r, window, cx)))
            });
            let advanced = choice(t, "export-advanced", tr!("export.advanced"), s.show_advanced, true).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(Modal::Export(d)) = &mut this.transfer.modal {
                        let _ = d.read_inputs(cx);
                        d.settings.show_advanced = !d.settings.show_advanced;
                        cx.notify();
                    }
                }),
            );
            body = body.child(row(
                t,
                tr!("export.refinement.title"),
                div().flex().gap(px(4.)).children(presets).child(advanced),
            ));
            if s.show_advanced {
                body = body
                    .child(row(t, tr!("export.surfaceDeviation"), field(t, &d.surface, "mm")))
                    .child(row(t, tr!("export.normalDeviation"), field(t, &d.normal, "deg")))
                    .child(row(t, tr!("export.maxEdge"), field(t, &d.edge, "mm, 0 is none")));
            }
        }
        let ready = d.ready();
        let ok = button(t, "export-run", tr!("export.confirm"), true, ready)
            .when(ready, |b| b.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.run_export(window, cx))));
        (body.into_any_element(), ok.into_any_element())
    }

    pub(super) fn run_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Modal::Export(d)) = &mut self.transfer.modal else { return };
        if let Err(why) = d.read_inputs(cx) {
            overlay::toast(cx, Toast::error(why));
            return;
        }
        let (settings, before, scope, start) = (d.settings.clone(), d.before.clone(), d.scope.clone(), d.start.clone());
        let flat = d.flat().cloned().filter(|_| settings.format.is_flat());
        let path = self.bench.files.read(cx).path().map(Path::to_path_buf);
        let Some(link) = self.viewport.read(cx).session_link(path.as_deref()) else { return };
        let colors: Option<(Value, Value)> =
            settings.format.takes_colors().then(|| self.viewport.read(cx).doc()).flatten().and_then(|doc| {
                Some((doc.get("palette")?.clone(), doc.get("bodyColors").cloned().unwrap_or(json!({}))))
            });
        let base = flat.as_ref().map_or(start.base.as_str(), FlatSource::label);
        let name = export_file_name(base, settings.format.ext(), stamp_now());
        let base_name = name.clone();
        let stored = prefs().export_dir.clone();
        let folder = self.bench.files.read(cx).save_folder();
        let dir = start_dir(stored.as_deref(), link.path.as_deref(), folder, dirs::document_dir());
        let pick = picker::pick_save_path(dir.as_deref(), &name);
        self.transfer.modal = None;
        window.focus(&self.focus, cx);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = pick.await else { return };
            let path = with_ext(&path.to_string_lossy(), settings.format);
            let colors = colors.as_ref().map(|(palette, body_colors)| Colors { palette, body_colors });
            let fields = export_fields(&settings, &scope, &start, flat.as_ref(), &path, colors);
            let client = link.client.clone();
            let Ok((token, stop)) = this.update_in(cx, |s, w, cx| {
                s.set_busy(tr!("export.busy", name = base_name.clone()), link.client.clone(), w, cx)
            }) else {
                return;
            };
            let task = stop.clone();
            let answer = cx
                .background_spawn(async move {
                    if task.is_set() {
                        return Err(Refused { message: "cancelled".into(), cancelled: true });
                    }
                    client.export(fields)
                })
                .await;
            let _ = this.update_in(cx, |s, w, cx| {
                s.end_busy(token, w, cx);
                match answer {
                    Ok(result) => {
                        let mut p = prefs();
                        p.export = settings.remembered(&before);
                        p.export_dir = export_dir_of(&path).map(str::to_owned);
                        drop(p);
                        overlay::toast(cx, Toast::info(written_summary(&written_paths(&result))));
                        let warnings = export_warnings(&result);
                        if let Some((_, first)) = warnings.first() {
                            let n = warnings.len();
                            let text = tr!("export.failedFeatures", n = n, first = first);
                            overlay::toast(cx, Toast::error(text));
                        }
                    }
                    Err(r) if r.cancelled => overlay::toast(cx, Toast::info(tr!("export.cancelled"))),
                    Err(r) => overlay::toast(cx, Toast::error(tr!("export.failed", error = r.message))),
                }
            });
        })
        .detach();
    }
}

/// Where the save dialog opens: the last export's folder, else where Save would, else Documents.
pub(super) fn start_dir(
    stored: Option<&str>,
    doc: Option<&Path>,
    folder: Option<&Path>,
    documents: Option<PathBuf>,
) -> Option<PathBuf> {
    stored.map(PathBuf::from).or_else(|| crate::files::save_dir(doc, folder)).or(documents)
}

fn export_group(g: &items::TreeGroup) -> TreeGroup {
    TreeGroup {
        label: g.label.clone(),
        bodies: g.bodies.iter().map(|b| b.id.clone()).collect(),
        children: g.children.iter().map(export_group).collect(),
    }
}

fn field(t: &Theme, input: &Entity<InputState>, unit: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().w(px(110.)).child(Input::new(input).text_size(px(FS_SMALL))))
        .child(note(t, unit))
}
