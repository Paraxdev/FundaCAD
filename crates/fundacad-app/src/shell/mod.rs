//! The workspace: a 36px title bar over the stage, where the 3D view runs full bleed and every panel floats over it.

pub(crate) mod announce;
mod ask_delete;
mod blend_panel;
mod body_rows;
mod build_chip;
mod canvas_menu;
mod describe;
mod freeform_panel;
mod geometry;
mod history;
mod history_menu;
mod history_tools;
mod hole_offset;
mod inspect;
mod inspector;
#[cfg(test)]
mod inspector_tests;
mod items;
mod items_params;
#[cfg(test)]
#[path = "items_params_tests.rs"]
mod items_params_tests;
pub(crate) mod layout;
mod light_ui;
pub mod mac_menu;
mod mechanism_panel;
mod mirror_card;
mod mirror_panel;
pub mod modal;
mod motion_range;
mod move_scale;
pub(crate) mod numpad;
pub(crate) mod offset_total;
mod panel_keys;
pub(crate) mod params;
mod pick_list;
mod prop_ui;
pub(crate) mod radial;
mod radial_size;
pub(crate) mod rail;
mod rail_menu;
pub(crate) mod ref_image;
pub(crate) mod regions;
#[cfg(test)]
#[path = "remembered_tests.rs"]
mod remembered_tests;
pub(crate) mod render_dock;
mod safe_banner;
pub(crate) mod sheets;
mod sketch;
mod sketch_lists;
#[cfg(test)]
mod sketch_tab_tests;
pub(crate) mod status;
mod step;
mod stress;
#[cfg(test)]
pub(crate) mod test_app;
mod text_fonts;
mod timeline;
mod titlebar;
mod tool_card;
mod tool_float;
mod tool_place;
#[cfg(test)]
pub(crate) use tool_card::done_at_once as tool_card_done_at_once;
pub(crate) use tool_card::{start as start_tool, start_at_once as start_tool_at_once};
pub(crate) mod tool_chrome;
pub mod transfer;
pub(crate) mod value_popup;
mod view_controls;
pub(crate) mod view_cube;

use std::collections::HashMap;

use fundacad_client::Doc;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use crate::document::{self, Document, Target};
use crate::theme::{self, ActiveTheme as _, FLOAT_GAP, S_1, UI_FONT};
use crate::ui::frost_flush;
use crate::viewport::Viewport;
use layout::{Area, Part, Place, RailAt};
pub use params::OpenParameters;
use regions::{Panel, Region};
pub(crate) use transfer::logic::append_features;
pub(crate) use transfer::tell_missing;
pub use transfer::{import_as_new, take_drop};
use value_popup::room::Side;

/// A History value being typed, keyed by its `Target::key`.
struct Field {
    input: Entity<InputState>,
    _events: Subscription,
}

pub struct Shell {
    viewport: Entity<Viewport>,
    announcer: Entity<announce::Announcer>,
    doc: Document,
    /// The document `doc` was read from, to tell a real change from the viewport redrawing.
    source: Option<Doc>,
    /// Bumped on every write of `source`, the Items row cache keys on it instead of comparing documents.
    source_gen: u64,
    /// `forms::changes` when `source` was read.
    source_forms: u64,
    /// The viewport's count of documents opened when `doc` was read, so a new one starts with the marker at its end.
    opened: u64,
    /// The viewport's move_based the move fields last showed.
    based: u64,
    /// The viewport's move_ticks the move fields last showed.
    move_ticks: u64,
    fields: HashMap<String, Field>,
    inspector: inspector::Ui,
    items_tab: usize,
    /// The last row click started a sketch.
    sketch_from_row: bool,
    items: items::ItemsState,
    timeline: timeline::Timeline,
    lists: sketch_lists::Lists,
    focus: FocusHandle,
    /// The Geometry tab's, so Delete and F2 leave the Items tree alone from there.
    geo_focus: FocusHandle,
    step: step::Step,
    described: Option<describe::Dialog>,
    naming_layout: Option<layout::Dialog>,
    bench: crate::workbench::Bench,
    params: Entity<params::ParamsPanel>,
    transfer: transfer::Transfer,
    rail: rail_menu::RailState,
    tool_float: std::rc::Rc<tool_float::Float>,
    tool_rows: tool_card::Rows,
    view_ctl: view_controls::State,
    cube: view_cube::CubeState,
    cube_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    ref_ui: ref_image::RefUi,
    render_readout: SharedString,
    /// Edit > Suppress reads this, not the Shell, since commands are checked while the Shell renders.
    suppressible: std::rc::Rc<std::cell::Cell<bool>>,
    _system: Subscription,
}

/// The stage's width, the window's less what the Render dock takes beside it, in the pixels of the area being drawn.
pub fn stage_w(window: &Window) -> f32 {
    let safe = crate::ui::compact::now().safe;
    window.viewport_size().width.as_f32() - (render_dock::reserved() + safe.left + safe.right) / window.area_zoom()
}

/// What the Render dock takes off the window's left and right edge.
pub fn dock_reserved() -> (f32, f32) {
    match layout::place(Part::Render) {
        Some(Place::Left) => (render_dock::reserved(), 0.),
        _ => (0., render_dock::reserved()),
    }
}

/// Ends what the panels keep beside the Shell of the document that closes: open entries, chips and picks.
pub fn forget_document(cx: &mut App) {
    tool_chrome::clear(cx);
    value_popup::continuity_chip::forget();
    value_popup::profile_chip::forget();
    tool_card::forget_committing();
    render_dock::forget_document(cx);
}

impl Shell {
    pub fn new(viewport: Entity<Viewport>, doc: Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let announcer = announce::install(cx);
        cx.observe_global::<crate::i18n::Switched>(|this, cx| {
            this.viewport.update(cx, |v, cx| v.reword_issues(cx));
            announce::Announcer::anew(&this.announcer, &this.viewport, cx);
        })
        .detach();
        // Note: a sketch tool puts its prompt up while the view draws, after the view told of its change.
        cx.observe_global::<tool_chrome::Shown>(|this, cx| {
            announce::Announcer::compare(&this.announcer, &this.viewport, cx);
        })
        .detach();
        cx.observe_in(&viewport, window, |this, _, window, cx| {
            this.sync(window, cx);
            this.watch_build(cx);
            announce::Announcer::compare(&this.announcer, &this.viewport, cx);
            if this.viewport.read(cx).pick_choice().is_none() {
                crate::overlay::close_menu_lit(window, cx);
            }
            cx.notify();
        })
        .detach();
        // A hidden panel takes its focused field or list out of the window, and no key reaches the bindings from there.
        cx.on_focus_lost(window, |this, window, cx| {
            let rest = crate::home::focus(cx).unwrap_or_else(|| this.focus.clone());
            window.focus(&rest, cx);
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.step_released(None);
                this.rail_cancel(cx);
                layout::cancel();
            }
        })
        .detach();
        // Note: Esc is bound to the escape command, and a binding runs before any key listener, so the flyout and
        // the panels' menus hear it here, ahead of the keymap.
        let (me, home) = (cx.weak_entity(), window.window_handle());
        cx.intercept_keystrokes(move |e, window, cx| {
            let k = &e.keystroke;
            if window.window_handle() != home {
                return;
            }
            // Every key, not only Esc: a tool's shortcut would send the draft to another tool than it was opened for.
            // Kept before the pad acts, as OK sends its keys on right after this one.
            if numpad::editing_draft() {
                panel_keys::keep_key(cx);
                numpad::keyboard(k, window, cx);
                cx.stop_propagation();
                return;
            }
            if k.key != "escape" || k.modifiers.modified() {
                return;
            }
            if layout::cancel() {
                panel_keys::keep_key(cx);
                cx.stop_propagation();
                window.refresh();
                return;
            }
            let stack = window.context_stack();
            let typing = tool_card::typing(&stack);
            let kept = me.update(cx, |s, cx| {
                s.escape_menu(&stack, typing, cx)
                    || s.rail_escape(typing, cx)
                    || s.sheet_escape(typing, cx)
                    || !crate::overlay::menu_open(cx)
                        && !stack.iter().any(|c| c.contains(crate::commands::MODAL))
                        && crate::guide::escape(typing, &s.viewport, cx)
            });
            if kept.unwrap_or(false) {
                panel_keys::keep_key(cx);
                cx.stop_propagation();
            }
        })
        .detach();
        render_dock::previews::init(cx);
        let bench = crate::workbench::Bench::new(&viewport, window, cx);
        cx.observe(&bench.overlay, |_, _, cx| cx.notify()).detach();
        cx.observe(&bench.files, |_, _, cx| cx.notify()).detach();
        let params = cx.new(|cx| params::ParamsPanel::new(viewport.clone(), window, cx));
        let mut params_open = params.read(cx).open;
        cx.observe(&params, move |_, panel, cx| {
            let open = panel.read(cx).open;
            if open != params_open {
                params_open = open;
                cx.notify();
            }
        })
        .detach();
        transfer::install(cx.weak_entity(), cx);
        let p = params.clone();
        crate::commands::register(
            cx,
            "parameters",
            crate::i18n::Label::Key("tool.parameters"),
            crate::commands::Group::Tools,
            move |_, cx| p.update(cx, |p, cx| p.toggle(cx)),
        );
        let me = cx.weak_entity();
        crate::commands::register(
            cx,
            "suppress",
            crate::i18n::Label::Key("menu.edit.suppress"),
            crate::commands::Group::Edit,
            move |window, cx| {
                let _ = me.update(cx, |s, cx| s.suppress_picked(window, cx));
            },
        );
        for (id, label) in [("toggle-items", "items.title"), ("toggle-history", "history.title")] {
            let me = cx.weak_entity();
            crate::commands::register(
                cx,
                id,
                crate::i18n::Label::Key(label),
                crate::commands::Group::View,
                move |_, cx| {
                    let _ = me.update(cx, |s, cx| {
                        match id {
                            "toggle-items" => s.view_ctl.toggle_items(),
                            _ => s.view_ctl.toggle_history(),
                        }
                        cx.notify();
                    });
                },
            );
        }
        #[cfg(feature = "shot")]
        view_controls::install_shot(cx.weak_entity(), cx);
        let suppressible = std::rc::Rc::new(std::cell::Cell::new(false));
        let on = suppressible.clone();
        crate::commands::set_enabled(cx, "suppress", move |_| on.get());
        tool_card::install(&viewport, cx.weak_entity(), cx);
        panel_keys::install(&viewport, cx.weak_entity(), cx);
        blend_panel::install(cx);
        let v = viewport.clone();
        cx.intercept_keystrokes(move |e, window, cx| {
            let m = e.keystroke.modifiers;
            if e.keystroke.key == "tab" && !panel_keys::key_kept() && !(m.control || m.alt || m.platform || m.function)
            {
                // The root binds Tab to walk the focus, so the capture hook never sees it.
                if render_dock::value_field::key(&e.keystroke, cx) || v.update(cx, |v, cx| v.area_tab(cx)) {
                    cx.stop_propagation();
                    return;
                }
                regions::tabbed(cx);
                v.update(cx, |v, cx| v.sketch_tab(&e.keystroke, window, cx));
            }
        })
        .detach();
        view_controls::install(&viewport, cx);
        view_controls::install_options(cx.weak_entity(), cx);
        regions::install(cx.weak_entity(), cx);
        step::install(&cx.weak_entity(), cx);
        describe::install(&viewport, cx.weak_entity(), cx);
        layout::install(cx.weak_entity(), cx);
        render_dock::install(&viewport, cx);
        canvas_menu::install(&viewport, window, cx);
        value_popup::install(&viewport, window, cx);
        radial::install(&viewport, window, cx);
        crate::viewport::material_drop::install(&viewport, cx);
        inspect::install(&viewport, cx);
        stress::install(&viewport, window, cx);
        ref_image::install(&viewport, cx);
        render_dock::picture_node::install(&viewport);
        light_ui::install(&viewport, cx);
        prop_ui::install(&viewport, cx);
        crate::plugins::install(&viewport, window, cx);
        let mut shell = Self {
            viewport,
            announcer,
            doc,
            source: None,
            source_gen: 0,
            source_forms: 0,
            opened: 0,
            based: 0,
            move_ticks: 0,
            fields: HashMap::new(),
            inspector: Default::default(),
            items_tab: 0,
            sketch_from_row: false,
            items: items::ItemsState::new(cx),
            timeline: timeline::Timeline::restored(),
            lists: Default::default(),
            focus: cx.focus_handle(),
            geo_focus: cx.focus_handle(),
            step: Default::default(),
            described: None,
            naming_layout: None,
            bench,
            params,
            transfer: transfer::Transfer::new(cx),
            rail: Default::default(),
            tool_float: Default::default(),
            tool_rows: Default::default(),
            view_ctl: view_controls::State::restored(),
            cube: Default::default(),
            cube_bounds: Default::default(),
            ref_ui: Default::default(),
            render_readout: crate::i18n::t("viewport.status.renderIdle").into(),
            suppressible,
            _system: theme::follow_system(window, cx),
        };
        shell.sync(window, cx);
        status::watch_render(cx);
        shell
    }

    /// Reads the shown document again when the viewport's has changed.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opened = self.viewport.read(cx).opened();
        let same_document = opened == self.opened;
        if !same_document {
            self.opened = opened;
            self.forget_opened(window, cx);
            cx.defer_in(window, |this, window, cx| this.check_links(true, window, cx));
        }
        self.select_committed(cx);
        self.items_follow_view(cx);
        let viewport = self.viewport.read(cx);
        // An STL has no steps, so History empties instead of keeping the last document's.
        let empty = Doc::new();
        let doc = viewport.doc().unwrap_or(&empty);
        let forms = crate::plugins::forms::changes();
        if self.source.as_ref() == Some(doc) && self.source_forms == forms {
            return self.sync_move_typed(window, cx);
        }
        let params_were = self.param_texts(cx);
        self.doc = Document::from_funda(self.doc.name.clone(), doc);
        self.source = Some(doc.clone());
        self.source_gen += 1;
        self.source_forms = forms;
        self.based = viewport.move_based();
        self.timeline_synced(doc, same_document);
        let mut texts: HashMap<String, String> = self.texts();
        texts.extend(self.factor_texts(cx));
        let params = self.param_texts(cx);
        texts.extend(self.total_texts(cx));
        texts.extend(self.radial_texts(cx));
        texts.extend(self.text_row_texts(cx));
        // A field the step leaves out keeps its input too, or a typed value next to it would take the focus from it.
        for (key, text) in self.number_row_texts(cx) {
            texts.entry(key).or_insert(text);
        }
        let stale: Vec<String> = (self.fields.keys())
            .filter(|k| !texts.contains_key(*k) && !params.contains_key(*k) && !sketch_lists::is_dim(k))
            .cloned()
            .collect();
        for key in stale {
            self.fields.remove(&key);
            self.forget_problem(&key);
        }
        self.sync_param_boxes(&params_were, &params, window, cx);
        let following = self.viewport.read(cx).extrude_follow_key();
        for (key, text) in texts {
            let Some(field) = self.fields.get(&key) else { continue };
            let focused = field.input.focus_handle(cx).is_focused(window);
            // As DimInput.updateFromCursor, the depth that follows the cursor shows in its field even while it has
            // focus, selected so typing replaces it.
            let live = focused && following.as_deref() == Some(key.as_str());
            if (!focused || live) && field.input.read(cx).value() != text {
                field.input.update(cx, |i, cx| {
                    i.set_value(text, window, cx);
                    if live {
                        i.select_all(window, cx);
                    }
                });
            }
        }
    }

    /// Starts the panels anew for a document just opened, before anything of the last one can commit into it.
    fn forget_opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::overlay::close_menus(window, cx);
        self.rail_cancel(cx);
        self.rail.opened_document();
        self.source = None;
        let typing = self.fields.values().any(|f| f.input.focus_handle(cx).is_focused(window));
        self.fields.clear();
        self.inspector = Default::default();
        self.items.forget(self.viewport.read(cx));
        self.timeline.forget();
        self.ref_ui = Default::default();
        if self.transfer.forget() || typing || window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
    }

    fn ensure_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_inspector_fields(window, cx);
        self.ensure_ref_fields(window, cx);
        self.ensure_light_fields(window, cx);
        self.ensure_prop_fields(window, cx);
        self.ensure_screenshot_fields(window, cx);
        self.ensure_versions(window, cx);
        let Some(open) = self.open_step() else { return };
        let wanted: Vec<(String, String)> = self.doc.features[open]
            .params
            .iter()
            .filter_map(|p| Some((p.target.as_ref()?.key(), history::format_value(p.value))))
            .collect();
        for (key, text) in wanted {
            self.field(&key, &text, window, cx);
        }
    }

    /// The text each editable value shows, by `Target::key`.
    fn texts(&self) -> HashMap<String, String> {
        let params = self.doc.features.iter().flat_map(|f| &f.params);
        params.filter_map(|p| Some((p.target.as_ref()?.key(), history::format_value(p.value)))).collect()
    }

    /// The input of an editable value, made on first use.
    fn field(&mut self, key: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(f) = self.fields.get(key) {
            return f.input.clone();
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text.to_string()));
        let owner = key.to_string();
        let events = cx.subscribe_in(&input, window, move |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit(&owner, window, cx);
            }
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.form_entered(&owner, window, cx);
            }
            if matches!(event, InputEvent::Change) {
                if let Some(f) = this.fields.get(&owner) {
                    let text = f.input.read(cx).value();
                    crate::guide::typed(&owner, &text, cx);
                }
                this.viewport.update(cx, |v, _| v.field_typed(&owner));
                this.typed_live(&owner, cx);
            }
        });
        self.fields.insert(key.to_string(), Field { input: input.clone(), _events: events });
        input
    }

    /// Applies what was typed, or puts the value back when it is not a number.
    fn commit(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.inspector_commit(key, window, cx)
            || self.ref_commit(key, window, cx)
            || self.light_commit(key, window, cx)
            || self.prop_commit(key, window, cx)
            || self.param_commit(key, window, cx)
            || self.dim_commit(key, cx)
            || self.screenshot_commit(key, cx)
            || key.starts_with("version:")
        {
            return;
        }
        let Some(field) = self.fields.get(key) else { return };
        let typed = field.input.read(cx).value();
        let current = self
            .doc
            .features
            .iter()
            .flat_map(|f| &f.params)
            .find(|p| p.target.as_ref().is_some_and(|t| t.key() == key));
        if let (Some(value), Some(param)) = (document::parse_value(&typed), current) {
            if value != param.value {
                if let Some(target) = param.target.clone() {
                    self.edit(target, value, cx);
                }
            }
        }
        self.sync(window, cx);
        let text = self.texts().remove(key).unwrap_or_default();
        if let Some(field) = self.fields.get(key) {
            field.input.update(cx, |i, cx| i.set_value(text, window, cx));
        }
    }

    fn edit(&mut self, target: Target, value: f64, cx: &mut Context<Self>) {
        let edited = self.viewport.update(cx, |v, cx| v.edit(move |d| document::apply(d, &target, value), cx));
        if let Err(why) = edited {
            log::info!("the edit was not applied: {why}");
        }
    }
}

impl Shell {
    fn parts_shown(&self, cx: &App) -> layout::Shown {
        let v = self.viewport.read(cx);
        let sketch = v.sketch_rail().is_some();
        layout::Shown::new([
            (Part::Items, self.view_ctl.items_shown()),
            (Part::History, self.view_ctl.history_shown() && !sketch),
            (Part::Sketch, sketch),
            (Part::Render, render_dock::dock_open(self.workspace(cx), crate::home::is_shown(cx), v.sketching())),
            (Part::Parameters, self.params.read(cx).open),
            (Part::Stress, stress::is_open(cx)),
            (Part::Plugins, crate::plugins::panel(cx).is_some() && !crate::plugins::sheet::host::is_open(cx)),
        ])
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = crate::ui::compact::begin(window, cx).on;
        announce::Announcer::follow(&self.announcer, &self.viewport, window, cx);
        let sketching = self.viewport.read(cx).sketch_rail().is_some();
        self.view_ctl.fold(layout::narrow(window), sketching);
        layout::begin(self.parts_shown(cx), cx);
        crate::inspector::expr::know(self.viewport.read(cx).doc());
        let t = cx.theme().clone();
        let t = &t;
        let gap = px(FLOAT_GAP);
        render_dock::value_field::sweep(cx);
        render_dock::ramp_editor::sweep(cx);
        regions::begin_frame(cx);
        let exporting = self.exporting();
        crate::guide::look(&self.viewport, exporting, cx);
        crate::guide::spots::begin(crate::guide::on(cx));
        render_dock::curve_editor::sweep(cx);
        self.ensure_fields(window, cx);
        self.step_follow(window, cx);
        self.suppressible.set(!self.picked_steps(cx).is_empty());
        self.viewport.update(cx, |v, cx| {
            v.set_background(crate::prefs::viewport_bg(t), cx);
            v.set_env_behind(v.backdrop() == crate::prefs::Background::Environment, cx);
        });
        if self.workspace(cx) == crate::viewport::studio::Workspace::Render {
            render_dock::ensure_search(&self.viewport.clone(), window, cx);
        }
        let run = self.tool_feature(cx);
        self.tool_float.follow(run.as_deref(), || self.rail.take_pressed());
        let cards = [
            (Panel::Tool, self.tool_card(t, window, cx)),
            (Panel::SketchMirror, self.mirror_card(t, cx)),
            (Panel::Reference, self.ref_image_card(t, cx)),
            (Panel::Light, self.light_card(t, cx)),
            (Panel::Prop, self.prop_card(t, cx)),
        ];
        let sketch = self.viewport.read(cx).sketch_rail().is_some();
        let card = if sketch && !compact { None } else { self.inspect_card(t, cx) };
        let mut up: Vec<(Panel, bool)> = Vec::new();
        {
            let v = self.viewport.read(cx);
            // A tool with a value box asks there, its sheet waits for the switch.
            let asks = v.mirror_view().is_some()
                || v.mechanism_view().is_some()
                || v.freeform_view().is_some()
                || v.running().is_some_and(|run| run.arm.is_none()) && !self.runs_a_popup(cx);
            up.extend(cards.iter().filter(|(_, c)| c.is_some()).map(|(p, _)| (*p, *p != Panel::Tool || asks)));
            up.extend(card.as_ref().map(|_| (Panel::Inspect, v.inspecting().card.is_some())));
        }
        self.sheets_follow(&up, self.workspace(cx) == crate::viewport::studio::Workspace::Render);
        let reserved = render_dock::reserved();
        let dock = self.render_dock(t, window, cx);
        // What a narrow window folds was asked before the dock took or gave its room.
        if render_dock::reserved() != reserved {
            cx.defer(|cx| cx.refresh_windows());
        }

        let items = self.view_ctl.items_shown().then(|| {
            let card = self.items_card(t, window, cx).key_context(regions::context(Region::Items));
            card.child(match self.items_tab {
                1 => regions::mark_by(Region::Items, &self.geo_focus, window, cx),
                _ => regions::held(Region::Items, &self.items.focus, window, cx),
            })
        });
        let mut tool = None;
        let cards: Vec<Div> = cards
            .into_iter()
            .filter_map(|(p, card)| {
                let frame = regions::around(Region::Panel(p), card?, window, cx);
                if p == Panel::Tool && !compact {
                    tool = Some(frame);
                    None
                } else if p == Panel::Tool {
                    Some(sheets::squeezed(frame.flex().flex_col()))
                } else {
                    Some(frame)
                }
            })
            .collect();
        if tool.is_none() {
            self.tool_float.hide();
        }
        let rail = self
            .tool_rail(t, window, cx)
            .key_context(regions::context(Region::Tools))
            .child(regions::mark(Region::Tools, window, cx).inset(-px(S_1)));
        let has_cards = !up.is_empty();
        let mut dock = dock;
        let mut panels: Vec<(Part, AnyElement)> = Vec::new();
        let mut rail_bar = None;
        let stage_cards: Vec<AnyElement> = if compact {
            let whole = |el: AnyElement| div().flex_1().min_h_0().w_full().child(el).into_any_element();
            let shown = match self.sheet() {
                None => None,
                Some(sheets::Sheet::Items) => items.map(|i| vec![i.into_any_element()]),
                Some(sheets::Sheet::Render) => dock.take().map(|d| vec![d]),
                Some(sheets::Sheet::Tool) => {
                    let card = card.map(|c| regions::around(Region::Panel(Panel::Inspect), c, window, cx));
                    has_cards.then(|| cards.into_iter().chain(card).map(IntoElement::into_any_element).collect())
                }
                Some(sheets::Sheet::Side) => Some(vec![whole(match self.sketch_palette(t, window, cx) {
                    Some(p) => p,
                    None => self
                        .history_card(t, window, cx)
                        .key_context(regions::context(Region::History))
                        .child(regions::mark(Region::History, window, cx))
                        .into_any_element(),
                })]),
            };
            let v = self.viewport.read(cx);
            let (focus, model) = match self.sheet() {
                Some(sheets::Sheet::Tool) => (v.tool_focus(), v.tool_model()),
                _ => Default::default(),
            };
            let parts = sheets::Parts {
                focus,
                model,
                clock: cx.background_executor().now(),
                rail,
                sheet: shown,
                column: self.view_controls(t, window, cx),
                cube: self.view_cube(t, window, cx).into_any_element(),
            };
            self.compact_stage(parts, t)
        } else {
            let palette = self.sketch_palette(t, window, cx);
            let history = (palette.is_none() && self.view_ctl.history_shown()).then(|| {
                self.history_card(t, window, cx)
                    .key_context(regions::context(Region::History))
                    .child(regions::mark(Region::History, window, cx))
                    .into_any_element()
            });
            panels.extend(items.map(|el| (Part::Items, el.into_any_element())));
            panels.extend(palette.map(|el| (Part::Sketch, el)));
            panels.extend(history.map(|el| (Part::History, el)));
            if self.params.read(cx).open && layout::hosted(Part::Parameters) {
                panels.push((Part::Parameters, self.params.clone().into_any_element()));
            }
            if stress::is_open(cx) && layout::hosted(Part::Stress) {
                panels.extend(stress::view(cx).map(|el| (Part::Stress, el.into_any_element())));
            }
            if layout::hosted(Part::Plugins) {
                panels.extend(crate::plugins::panel(cx).map(|el| (Part::Plugins, el.into_any_element())));
            }
            if layout::place(Part::Render) == Some(Place::Float) {
                panels.extend(dock.take().map(|el| (Part::Render, el)));
            }
            let rail = layout::scaled(Area::Rail, rail);
            let (mut rail_left, mut rail_right) = (None, None);
            match layout::rail() {
                RailAt::Left => rail_left = Some(rail),
                RailAt::Right => rail_right = Some(rail),
                RailAt::Top => rail_bar = (layout::bar() > 0.).then_some(rail),
            }
            let cards = cards.into_iter().map(IntoElement::into_any_element).collect();
            let left = div()
                .absolute()
                .top(gap)
                .bottom(gap)
                .left(gap)
                .flex()
                .gap(gap)
                .child(
                    div()
                        .relative()
                        .h_full()
                        .flex()
                        .flex_col()
                        .gap(gap)
                        .child(
                            canvas(
                                |b, window, _| {
                                    value_popup::room::set_panel_right(b.right().as_f32());
                                    if value_popup::room::set_box("panel", Side::Left, Some(b)) {
                                        window.refresh();
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .size_full(),
                        )
                        .children(layout::column(Place::Left, &mut panels, cards, cx)),
                )
                .children(rail_left);
            let column = layout::column(Place::Right, &mut panels, vec![], cx);
            if column.is_none() {
                value_popup::room::set_box("column", Side::Right, None);
            }
            let card = card.map(|c| regions::around(Region::Panel(Panel::Inspect), c, window, cx));
            if card.is_none() {
                params::place::set_card_h(None);
                value_popup::room::set_card(None);
            }
            let right = div()
                .absolute()
                .top(gap)
                .bottom(gap)
                .right(gap)
                .flex()
                .items_start()
                .gap(gap)
                // FundaCAD 1's narrow stage rule: a card opens to the left of the view controls, which keep their place.
                .child(
                    div()
                        .relative()
                        .child(self.view_controls(t, window, cx))
                        .child(
                            canvas(
                                |b, window, _| {
                                    value_popup::room::set_rail_left(b.origin.x.as_f32());
                                    if value_popup::room::set_box("controls", Side::Right, Some(b)) {
                                        window.refresh();
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(view_cube::MARGIN - FLOAT_GAP))
                                .right(relative(1.))
                                .pr(px(view_cube::MARGIN))
                                .child(self.view_cube(t, window, cx))
                                .child(value_popup::room::measure(value_popup::room::set_cube)),
                        )
                        .children(card.map(|c| {
                            let w = params::place::card_w(stage_w(window));
                            // Under the view cube, as FundaCAD 1's floating panels sit.
                            let top = view_cube::MARGIN + view_cube::size() + FLOAT_GAP;
                            div()
                                .absolute()
                                .top(px(top))
                                .right(relative(1.))
                                .w(px(w + FLOAT_GAP))
                                .pr(gap)
                                .child(layout::scaled(Area::Panels, c))
                                .child(
                                    canvas(
                                        move |bounds, window, _| {
                                            let moved = value_popup::room::set_card(Some(bounds));
                                            if params::place::set_card_h(Some(top + bounds.size.height / px(1.)))
                                                || moved
                                            {
                                                window.refresh();
                                            }
                                        },
                                        |_, _, _, _| {},
                                    )
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .size_full(),
                                )
                        })),
                )
                .children(rail_right)
                .children(column.map(|c| c.child(value_popup::room::measure_box("column", Side::Right))));
            let floats = layout::floats(&mut panels, cx);
            [left.into_any_element(), right.into_any_element()].into_iter().chain(floats).collect()
        };
        let aside = layout::hosted(Part::Parameters);
        let dock = dock.map(|d| layout::scaled(Area::Panels, d));
        let (dock_left, dock) = match layout::place(Part::Render) {
            Some(Place::Left) => (dock, None),
            _ => (None, dock),
        };
        // The value box floats over the model and counts as part of it for F6, though it draws above the cards.
        let popup = self
            .popup_card(t, window, cx)
            .map(|p| div().absolute().size_full().key_context(regions::context(Region::Model)).child(p));
        value_popup::room::sweep_popup();
        let pad = numpad::view(
            t,
            self.viewport.read(cx).extrude_depth_step(false).unwrap_or_else(|| self.viewport.read(cx).grid_step_mm()),
            window,
            cx,
        );
        // A phone has no room for the hints beside a value box or the number pad.
        let hints = !(crate::ui::compact::now().tight || compact && (popup.is_some() || pad.is_some()));
        // Hide the stale viewport readout while the keypad owns the draft.
        let popup = popup.filter(|_| !numpad::editing_draft());
        let chrome = tool_chrome::current(self.viewport.read(cx), cx);
        // A phone's rail names the tool already, so a pill with nothing to add stays away. It has the height for one
        // line, and the news goes first.
        let news = compact && self.viewport.read(cx).news().is_some();
        let prompt = chrome
            .filter(|c| hints && !(compact && c.prompt.is_empty()) && !news)
            .map(|c| tool_chrome::pill::pill(t, &c, stage_w(window)));
        if prompt.is_none() {
            tool_chrome::pill::set_top(None);
            value_popup::room::set_box("pill", Side::Middle, None);
        }
        let status = {
            let v = self.viewport.read(cx);
            let readouts = status::Readouts {
                render: self.render_readout.clone(),
                render_info: v.render_info().into(),
                rebuild: match v.rebuild_ms() {
                    Some(ms) => crate::i18n::tr!("viewport.status.rebuild", ms = ms.round()),
                    None => crate::i18n::t("viewport.status.rebuildWaiting"),
                }
                .into(),
                selection: v.selection_readout(),
                measured: v.quick_readout(),
                prompt: tool_chrome::said_line(v, compact, hints, prompt.is_some()),
            };
            status::readouts(t, readouts, window)
        };

        let actions = self.action_row(t, pad.is_some(), cx);
        mac_menu::soon(cx);

        // Actions go only to the window root while nothing has focus, so the shell takes it.
        if window.focused(cx).is_none() || render_dock::focus_lost(&self.viewport, window, cx) {
            window.focus(&self.focus, cx);
        }
        let stage = self.viewport.update(cx, |v, cx| v.canvas_focus(cx));
        let stage_ring = regions::held(Region::Model, &stage, window, cx);
        let menu_ring = regions::mark(Region::Menubar, window, cx);
        let (bar, foot) = match compact {
            true => (self.compact_titlebar(t, menu_ring, has_cards, cx), self.compact_foot(t, has_cards, cx)),
            false => (Some(self.titlebar(t, menu_ring, cx)), None),
        };
        // The title bar holds the notices, the compact one has no room for them.
        let notice = (compact && !crate::overlay::menu_open(cx)).then(|| {
            let slot = crate::overlay::notice_slot(t, cx).h(px(crate::ui::compact::TARGET));
            let (left, right) = sheets::notice_span();
            div().absolute().top(px(S_1)).left(px(left)).right(px(right)).flex().child(slot)
        });
        let safe = crate::ui::compact::now().safe;
        let params = self.params.clone();
        let files = self.bench.files.read(cx);
        (self.doc.name, self.doc.dirty) = (files.name(), files.dirty());
        div()
            .size_full()
            .track_focus(&self.focus)
            .key_context(crate::commands::key_context(cx))
            .on_action(crate::commands::on_run)
            .on_action(mac_menu::on_pick)
            .on_action(mac_menu::on_pick_row)
            .on_action(|_: &mac_menu::Minimize, window, _| window.minimize_window())
            .on_action(|_: &mac_menu::Zoom, window, _| window.zoom_window())
            .on_action(move |_: &OpenParameters, _, cx| params.update(cx, |p, cx| p.toggle(cx)))
            .capture_any_mouse_down(cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                this.step_pointer(ev.position, true, cx);
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                numpad::moved(ev, window);
                this.step_pointer(ev.position, false, cx)
            }))
            .capture_key_up(cx.listener(|this, ev: &KeyUpEvent, _, _| this.step_released(Some(&ev.keystroke.key))))
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                // A key an interceptor used up still comes by here.
                if panel_keys::key_kept()
                    || numpad::keyboard(&ev.keystroke, window, cx)
                    || this.step_spent()
                    || render_dock::value_field::key(&ev.keystroke, cx)
                    || render_dock::ramp_editor::key(&ev.keystroke, &window.context_stack(), &this.viewport, cx)
                    || render_dock::curve_editor::key(&ev.keystroke, &window.context_stack(), &this.viewport, cx)
                    || render_dock::shader_editor::key(&ev.keystroke, &this.viewport, window, cx)
                    || this.walk_key_hook(&ev.keystroke, window, cx)
                    || this.popup_key(&ev.keystroke, window, cx)
                    || this.field_escape(&ev.keystroke, window, cx)
                    || this.history_menu_key(&ev.keystroke, window, cx)
                    || render_dock::tracer_key(&ev.keystroke, &this.focus, &this.viewport, window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| match this.form_enter(ev, window, cx) {
                true => cx.stop_propagation(),
                false => this.history_key(ev, window, cx),
            }))
            .flex()
            .flex_col()
            .font_family(UI_FONT)
            .pt(px(safe.top))
            .pr(px(safe.right))
            .pb(px(safe.bottom))
            .pl(px(safe.left))
            .bg(if compact { t.panel } else { t.bg })
            .text_color(t.text)
            .child(regions::presses())
            .child(layout::listen())
            .children(bar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .pt(px(layout::bar()))
                    .bg(t.viewport_bg)
                    .children(dock_left)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .relative()
                            .child(
                                div()
                                    .absolute()
                                    .size_full()
                                    .key_context(regions::context(Region::Model))
                                    .capture_any_mouse_down(cx.listener(|this, _, _, cx| this.view_pressed(cx)))
                                    .child(self.viewport.clone())
                                    .child(stage_ring),
                            )
                            .children(self.combs_layer(cx))
                            .children(stage_cards)
                            .children(tool.map(|card| self.floating_tool(card, cx)))
                            .child(status)
                            .children(prompt)
                            .children(popup)
                            .children(actions)
                            .children(notice)
                            .children((!aside).then(|| layout::scaled(Area::Panels, self.params.clone())))
                            .children(
                                stress::view(cx)
                                    .filter(|_| !layout::hosted(Part::Stress))
                                    .map(|v| layout::scaled(Area::Panels, v)),
                            )
                            .children(self.shader_editor(t, cx))
                            .children(crate::plugins::views(cx))
                            .children(
                                crate::plugins::panel(cx)
                                    .filter(|_| !layout::hosted(Part::Plugins))
                                    .map(|v| layout::scaled(Area::Panels, v)),
                            )
                            .child(layout::measure_stage())
                            .children(layout::ghost(t))
                            .children(safe_banner::view(t))
                            .children(crate::home::view(t, window, cx)),
                    )
                    .children(dock)
                    .children(rail_bar.map(|rail| {
                        let bar = div().absolute().top_0().left_0().right_0().h(px(layout::bar())).px(gap);
                        bar.flex().items_center().bg(t.panel).border_b_1().border_color(t.line).child(rail)
                    })),
            )
            .children(foot.filter(|_| !crate::plugins::sheet::host::is_open(cx)))
            .children(self.history_menu(t, cx))
            .children(self.transfer_modal(t, window, cx))
            .children(self.description_dialog(t, cx))
            .children(self.layout_dialog(t, cx))
            .children(crate::prefs::view(cx))
            .children(crate::prefs::shortcuts::view(cx))
            .child(frost_flush(self.viewport.clone()))
            .child(crate::files::drop::hint(t, self.drop_says(cx)))
            .children(crate::diag::view(cx))
            .children(render_dock::script_node::view(t, cx))
            .children(render_dock::source_picker::view(t, &self.viewport, window, cx))
            .children(render_dock::material_picker::view(t, &self.viewport, window, cx))
            .child(self.bench.overlay.clone())
            .children(pad)
            .children(crate::guide::layer(t, &self.viewport, cx))
            .child(self.announcer.clone())
    }
}

#[cfg(test)]
mod tests {
    use gpui::AssetSource as _;

    use crate::assets::Assets;
    use crate::document::Document;

    /// Every name the shell draws, the rail's and the sample document's included.
    #[test]
    fn every_glyph_is_in_the_icon_pack() {
        let fixed = [
            "caretDown",
            "caretLeft",
            "caretRight",
            "menu",
            "screenLandscape",
            "screenPortrait",
            "screenTurn",
            "close",
            "error",
            "warning",
            "home",
            "undo",
            "redo",
            "primitive",
            "sync",
            "visible",
            "hidden",
            "pen",
            "text",
            "import",
            "more",
            "skipStart",
            "stepBack",
            "stepForward",
            "skipEnd",
            "magnet",
            "views",
            "view-reset",
            "view-matcap",
            "view-realtime",
            "view-pathtraced",
            "shaded",
            "camera",
            "versions",
            "history",
            "bug",
        ];
        let doc = Document::sample();
        let from_doc = doc.features.iter().map(|f| f.glyph);
        let missing: Vec<_> = fixed
            .into_iter()
            .chain(from_doc)
            .chain(super::rail::glyphs())
            .filter(|g| Assets.load(&crate::ui::icon_path(g)).ok().flatten().is_none())
            .collect();
        assert!(missing.is_empty(), "missing icons: {missing:?}");
    }
}
