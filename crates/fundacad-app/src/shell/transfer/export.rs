//! The Export dialog and the export it sends.

use std::path::{Path, PathBuf};

use fundacad_client::transfer::export::{
    clamp_tolerance, export_dir_of, export_fields, export_file_name, export_warnings, scope_from_selection,
    written_paths, BodyScope, Colors, ExportFormat, ExportSettings, ExportStart, Faceting, FlatSource, NamedBody,
    Refinement, TreeGroup,
};
use fundacad_client::Refused;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use serde_json::Value;

use super::export_rows::{more_changed, number, zips};
use super::logic::{flat_sources, stamp_now, typed_number, with_ext, with_preset, written_summary};
use super::zipped::Zipped;
use super::{picker, prefs, Modal, Shell};
use crate::files::dialog::may_replace;
use crate::i18n::{self, tr};
use crate::items;
use crate::overlay::{self, Toast};
use crate::plugins::project;
use crate::shell::render_dock::selected_bodies;

pub(super) struct ExportDialog {
    pub(super) settings: ExportSettings,
    before: ExportSettings,
    pub(super) start: ExportStart,
    pub(super) scope: BodyScope,
    pub(super) bodies: usize,
    pub(super) sources: Vec<FlatSource>,
    pub(super) source: usize,
    /// Whether More options is unfolded, at first when a value in it is not the default.
    pub(super) open: bool,
    /// What the number fields fall back to while their text is no number.
    base: (Faceting, f64),
    pub(super) tolerance: Entity<InputState>,
    pub(super) surface: Entity<InputState>,
    pub(super) normal: Entity<InputState>,
    pub(super) edge: Entity<InputState>,
    pub(super) scroll: ScrollHandle,
    _typed: Vec<Subscription>,
}

fn typed(input: &Entity<InputState>, cx: &App) -> Result<Option<f64>, String> {
    typed_number(&input.read(cx).value(), i18n::decimal_mark())
}

impl ExportDialog {
    /// Takes the typed numbers, keeping the earlier value for text that is no number. Returns the first ambiguous one.
    pub(super) fn read_inputs(&mut self, cx: &App) -> Result<(), String> {
        let mut problem = None;
        let format = self.settings.format;
        // A field the format does not show must not stop its export.
        let mut read = |input: &Entity<InputState>, shown: bool| {
            typed(input, cx).unwrap_or_else(|why| {
                if shown {
                    problem.get_or_insert(why);
                }
                None
            })
        };
        let (faceting, tolerance) = self.base;
        self.settings.faceting = faceting;
        self.settings.refinement = Refinement::of(&faceting);
        if let Some(v) = read(&self.surface, format.is_mesh()) {
            self.settings.set_faceting(v, |f| &mut f.surface_deviation);
        }
        if let Some(v) = read(&self.normal, format.is_mesh()) {
            self.settings.set_faceting(v, |f| &mut f.normal_deviation);
        }
        if let Some(v) = read(&self.edge, format.is_mesh()) {
            self.settings.set_faceting(v, |f| &mut f.max_edge_length);
        }
        self.settings.tolerance = read(&self.tolerance, format.is_flat()).map_or(tolerance, clamp_tolerance);
        problem.map_or(Ok(()), Err)
    }

    pub(super) fn pick_format(&mut self, format: ExportFormat) {
        self.settings.format = format;
        self.open |= more_changed(&self.settings);
    }

    pub(super) fn toggle_more(&mut self) {
        self.open = !self.open;
        self.settings.show_advanced = self.open;
    }

    #[cfg(test)]
    pub(super) fn focus_deviation(&self, window: &mut Window, cx: &mut App) {
        self.surface.update(cx, |i, cx| i.focus(window, cx));
    }

    /// A drawing needs something to draw.
    pub(super) fn ready(&self) -> bool {
        !self.settings.format.is_flat() || self.flat().is_some()
    }

    pub(super) fn flat(&self) -> Option<&FlatSource> {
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
        if settings.format.is_flat() && sources.is_empty() {
            settings.format = ExportFormat::Stl;
        }
        let (start, bodies) = self.export_start(cx);
        let input = |v: f64, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).default_value(number(v)))
        };
        let f = settings.faceting;
        let fields = [settings.tolerance, f.surface_deviation, f.normal_deviation, f.max_edge_length]
            .map(|v| input(v, window, cx));
        let typed = fields.iter().map(|i| {
            cx.subscribe(i, |this, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    if let Some(d) = this.export_dialog() {
                        let _ = d.read_inputs(cx);
                        cx.notify();
                    }
                }
            })
        });
        let _typed = typed.collect();
        let [tolerance, surface, normal, edge] = fields;
        let dialog = ExportDialog {
            open: settings.show_advanced || more_changed(&settings),
            base: (f, settings.tolerance),
            tolerance,
            surface,
            normal,
            edge,
            scroll: ScrollHandle::new(),
            _typed,
            bodies,
            before,
            settings,
            scope: start.scope.clone(),
            start,
            sources,
            source: 0,
        };
        self.open_modal(Modal::Export(Box::new(dialog)), window, cx);
    }

    /// Where Export starts from the bodies selected in the view, named as the Items list names them, and how many
    /// bodies there are.
    fn export_start(&self, cx: &App) -> (ExportStart, usize) {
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
        (scope_from_selection(&selected, &named, &folders, &self.doc.name), bodies.len())
    }

    pub(in crate::shell) fn exporting(&mut self) -> bool {
        self.export_dialog().is_some()
    }

    pub(super) fn export_dialog(&mut self) -> Option<&mut ExportDialog> {
        match &mut self.transfer.modal {
            Some(Modal::Export(d)) => Some(d),
            _ => None,
        }
    }

    pub(super) fn pick_refinement(&mut self, r: Refinement, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.export_dialog() else { return };
        d.settings.pick_refinement(r);
        let f = d.settings.faceting;
        d.base.0 = f;
        for (input, v) in
            [(&d.surface, f.surface_deviation), (&d.normal, f.normal_deviation), (&d.edge, f.max_edge_length)]
        {
            input.update(cx, |i, cx| i.set_value(number(v), window, cx));
        }
        cx.notify();
    }

    pub(super) fn run_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Modal::Export(d)) = &mut self.transfer.modal else { return };
        if let Err(why) = d.read_inputs(cx) {
            // The number it is about may sit in the closed fold.
            d.open = true;
            cx.notify();
            overlay::toast(cx, Toast::error(why));
            return;
        }
        let (settings, before, scope, start) = (d.settings.clone(), d.before.clone(), d.scope.clone(), d.start.clone());
        let flat = d.flat().cloned().filter(|_| settings.format.is_flat());
        let path = self.bench.files.read(cx).path().map(Path::to_path_buf);
        let Some(link) = self.viewport.read(cx).session_link(path.as_deref()) else { return };
        let colors = settings.format.takes_colors().then(|| {
            let v = self.viewport.read(cx);
            let every: Vec<&str> = v.bodies().iter().map(|b| b.id.as_str()).collect();
            shown_colors(settings.format, v.doc(), &scope, &start, &every)
        });
        let base = flat.as_ref().map_or(start.base.as_str(), FlatSource::label);
        let zips = cfg!(any(target_os = "android", target_os = "ios")) && zips(settings.format, &scope);
        let name = export_file_name(base, if zips { "zip" } else { settings.format.ext() }, stamp_now());
        let base_name = name.clone();
        let stored = prefs().export_dir.clone();
        let folder = self.bench.files.read(cx).save_folder();
        let dir = start_dir(stored.as_deref(), link.path.as_deref(), folder, dirs::document_dir());
        let pick = picker::pick_save_path(window, dir.as_deref(), &name, settings.format, cx);
        self.transfer.modal = None;
        window.focus(&self.focus, cx);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) = pick.await else { return };
            let picked = file.path().to_owned();
            let zipped = match zips.then(|| Zipped::new(&picked)).transpose() {
                Ok(zipped) => zipped,
                Err(e) => {
                    let _ = cx.update(|_, cx| overlay::toast(cx, Toast::error(tr!("export.failed", error = e))));
                    return;
                }
            };
            let to = zipped.as_ref().map_or_else(|| picked.clone(), Zipped::path);
            let path = with_ext(&to.to_string_lossy(), settings.format);
            let folder = matches!(scope, BodyScope::Separate | BodyScope::SelectedSeparate);
            if !folder && zipped.is_none() && !may_replace(&picked, Path::new(&path), cx).await {
                return;
            }
            let colors = colors.as_ref().map(|(palette, body_colors)| Colors { palette, body_colors });
            let mut fields = export_fields(&settings, &scope, &start, flat.as_ref(), &path, colors);
            let client = link.client.clone();
            let Ok((token, stop)) = this.update_in(cx, |s, w, cx| {
                s.viewport.read(cx).export_whole(&mut fields);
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
                    let result = client.of(task.1).export(fields)?;
                    let written = written_paths(&result);
                    if cfg!(target_os = "ios") && written.is_empty() {
                        return Ok((result, written));
                    }
                    let written = match zipped {
                        Some(zipped) => {
                            vec![zipped.pack(&written).map_err(|message| Refused { message, cancelled: false })?]
                        }
                        None => written,
                    };
                    Ok((result, written))
                })
                .await;
            if this.update_in(cx, |s, w, cx| s.end_busy(token, w, cx)).is_err() {
                return;
            }
            let (result, mut written) = match answer {
                Ok(done) => done,
                Err(r) => {
                    let toast = if r.cancelled {
                        Toast::info(tr!("export.cancelled"))
                    } else {
                        Toast::error(tr!("export.failed", error = r.message))
                    };
                    let _ = cx.update(|_, cx| overlay::toast(cx, toast));
                    return;
                }
            };
            let Some(picked) = file.finish_transfer(&mut written, stop.is_set()).await else {
                let message = if written.is_empty() { written_summary(&written) } else { tr!("export.cancelled") };
                let _ = cx.update(|_, cx| overlay::toast(cx, Toast::info(message)));
                return;
            };
            let _ = this.update_in(cx, |_, _, cx| {
                let mut p = prefs();
                p.export = settings.remembered(&before);
                p.export_dir = export_dir_of(&picked.to_string_lossy()).map(str::to_owned);
                drop(p);
                for path in &written {
                    crate::diag::trail::file("exported", Path::new(path));
                }
                overlay::toast(cx, Toast::info(written_summary(&written)));
                tell_missing(&export_warnings(&result), cx);
            });
        })
        .detach();
    }
}

/// The palette and `bodyColors` of the exported bodies as the view shows them, a material's color included.
pub(super) fn shown_colors(
    format: ExportFormat,
    doc: Option<&fundacad_client::Doc>,
    scope: &BodyScope,
    start: &ExportStart,
    every: &[&str],
) -> (Value, Value) {
    let max = if format.takes_looks() { usize::MAX } else { project::MAX_FILAMENTS };
    match scope {
        BodyScope::Body(id) => project::colors(doc, &[id], max),
        BodyScope::Selected | BodyScope::SelectedSeparate => {
            project::colors(doc, &start.selected.iter().map(String::as_str).collect::<Vec<_>>(), max)
        }
        BodyScope::All | BodyScope::Separate => project::colors(doc, every, max),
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

/// Says which features failed while a file was written, as their bodies are not in it.
fn tell_missing(warnings: &[(Option<String>, String)], cx: &mut App) {
    if let Some((_, first)) = warnings.first() {
        let text = tr!("export.failedFeatures", n = warnings.len(), first = first);
        overlay::toast(cx, Toast::error(text));
    }
}
