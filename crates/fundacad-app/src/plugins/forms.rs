//! Feature forms a package describes in `ui/<featureType>.json` (plugins-v2 migration slice 6), read into the same
//! FeatureKind a compiled in plugin gives: its rows, which apply and what they are called, the values they take, and
//! the tool that starts one on what is picked. The texts are the package's own, read in the language of the run.

#[cfg(test)]
#[path = "forms_tests.rs"]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use super::features::{FeatureKind, FileField};
use super::ui_tree::{self, Kind as Node, NumKind, Strings};
use crate::inspector::{ChoiceField, Kind, Opt, Rule, TargetField, TargetKind, ToggleField};
use crate::selection::{Pick, PickKind, Selection};
use crate::tools::{Start, Target, Tool};

static FORMS: Mutex<Vec<&'static FeatureKind>> = Mutex::new(Vec::new());
static CHANGES: AtomicU64 = AtomicU64::new(0);
/// The language and text each form was read from, so finding the package again reads only what changed.
static SOURCES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

fn leak<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

fn text(s: &str) -> &'static str {
    super::running::interned(s.to_owned())
}

pub struct Form {
    ty: &'static str,
    /// Each field's node, for its condition, labels, default and rule.
    fields: BTreeMap<String, ui_tree::Node>,
    /// Lists whose items each get the rows of a repeat, their fields in `fields` as `<list>.*.<row>`.
    repeats: Vec<Repeat>,
    defaults: Map<String, Value>,
    strings: Strings,
    targets: Vec<Aim>,
    one_body: &'static str,
    pick_target: &'static str,
    /// Added to the document as soon as what is picked fills it, the new step then edited in place.
    pub at_once: bool,
    /// Fields whose start value is read from the view, in place of their default.
    from_view: Vec<(&'static str, View)>,
    pub reopens: bool,
    stands_alone: bool,
    waits_for: Option<&'static str>,
    /// What OK says while the `waitsFor` list is empty, which it then refuses.
    waits_hint: Option<&'static str>,
    pub tool: Tool,
}

/// A target row in the order of the tree. `optional`: its `min` is 0, so leaving it empty is a valid feature.
/// `many`: a bodies target whose `max` is above 1 takes every body picked as a list.
struct Aim {
    field: &'static str,
    pick: PickKind,
    optional: bool,
    many: bool,
    /// Its `max` is 1.
    one: bool,
    /// How many picks it needs, its `min` where that is above 1.
    least: usize,
    hint: Option<&'static str>,
}

impl Aim {
    fn short_in(&self, f: &Map<String, Value>) -> bool {
        let picks = |v: &Value| v.as_array().map_or(1, Vec::len);
        self.least > 1 && f.get(self.field).is_none_or(|v| blank(Some(v)) || picks(v) < self.least)
    }
}

struct Repeat {
    field: &'static str,
    key: String,
    rows: Vec<ui_tree::Node>,
}

/// What the view can give a field when a tool starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    /// The Overhang card's build direction, one of +Z -Z +X -X +Y -Y.
    BuildDirection,
}

thread_local! {
    /// The view's build direction when a form's tool starts, which `Form::start` cannot read itself.
    static BUILD_DIRECTION: std::cell::Cell<&'static str> = const { std::cell::Cell::new("+Z") };
}

pub fn set_build_direction(dir: &'static str) {
    BUILD_DIRECTION.with(|d| d.set(dir));
}

/// The form's own settings, the root's `form` object: its icon, whether it is added at once, and fields read from
/// the view.
#[derive(Debug, Default, PartialEq)]
pub struct Meta {
    pub glyph: Option<String>,
    pub at_once: bool,
    pub from_view: Vec<(String, View)>,
    /// History's Edit reopens a saved step in the tool, while the package's logic holds the view for the type.
    pub reopens: bool,
    /// The feature is whole without any pick: it starts on an empty document and its tool asks for none. What is
    /// picked already still goes into its optional targets.
    pub stands_alone: bool,
    /// A repeated list that leaves a step waiting for its first item while it is empty.
    pub waits_for: Option<String>,
    /// A key into the package's locales, said by OK while the `waitsFor` list is empty.
    pub waits_hint: Option<String>,
}

const MAX_FROM_VIEW: usize = 16;

fn glyph_ok(g: &str) -> bool {
    !g.is_empty()
        && g.len() <= 64
        && g.split('/').count() <= 2
        && g.split('/').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
}

/// Splits a form's JSON into its tree and its `form` settings.
pub fn parse(json: &str) -> Result<(ui_tree::Node, Meta), String> {
    if json.len() > ui_tree::MAX_TREE_BYTES {
        return Err("the tree is larger than 1 MB".into());
    }
    let mut v: Value = serde_json::from_str(json).map_err(|e| format!("the tree is not JSON: {e}"))?;
    let raw = v.as_object_mut().and_then(|o| o.remove("form"));
    let mut meta = Meta::default();
    if let Some(raw) = raw {
        let o = raw.as_object().ok_or("root.form is not an object")?;
        for (k, x) in o {
            match k.as_str() {
                "glyph" => match x.as_str() {
                    Some(g) if glyph_ok(g) => meta.glyph = Some(g.to_owned()),
                    _ => return Err("root.form.glyph is not a plain icon name".into()),
                },
                "addAtOnce" => meta.at_once = x.as_bool().ok_or("root.form.addAtOnce is not true or false")?,
                "reopens" => meta.reopens = x.as_bool().ok_or("root.form.reopens is not true or false")?,
                "standsAlone" => meta.stands_alone = x.as_bool().ok_or("root.form.standsAlone is not true or false")?,
                "waitsFor" => match x.as_str() {
                    Some(f) if !f.is_empty() && f.len() <= 64 => meta.waits_for = Some(f.to_owned()),
                    _ => return Err("root.form.waitsFor is not a field name".into()),
                },
                "waitsForHint" => match x.as_str() {
                    Some(k) if !k.is_empty() && k.len() <= 128 => meta.waits_hint = Some(k.to_owned()),
                    _ => return Err("root.form.waitsForHint is not a locale key".into()),
                },
                "fromView" => {
                    let m = x.as_object().ok_or("root.form.fromView is not an object")?;
                    if m.len() > MAX_FROM_VIEW {
                        return Err(format!("root.form.fromView names more than {MAX_FROM_VIEW} fields"));
                    }
                    for (field, what) in m {
                        let view = match what.as_str() {
                            Some("buildDirection") => View::BuildDirection,
                            _ => return Err(format!("root.form.fromView.{field} is not known")),
                        };
                        meta.from_view.push((field.clone(), view));
                    }
                }
                _ => return Err(format!("root.form has an unknown key `{k}`")),
            }
        }
    }
    let tree = ui_tree::parse(&serde_json::to_string(&v).map_err(|e| e.to_string())?)?;
    Ok((tree, meta))
}

fn blank(v: Option<&Value>) -> bool {
    v.is_none_or(|v| v.is_null() || v == "" || v.as_array().is_some_and(Vec::is_empty))
}

fn no_start(_: &crate::tools::Doc, _: &Selection) -> Result<Start, String> {
    Err("a package form starts through its form".into())
}

impl Form {
    /// The values with the tree's defaults in place of what a feature leaves out, as its builder reads them.
    fn with_defaults(&self, v: &Map<String, Value>) -> Map<String, Value> {
        let mut out = v.clone();
        for (k, d) in &self.defaults {
            if blank(out.get(k)) {
                out.insert(k.clone(), d.clone());
            }
        }
        out
    }

    /// A field's node, a repeated row's for `<list>.<key>.<row>`.
    fn node(&self, field: &str) -> Option<&ui_tree::Node> {
        self.fields.get(field).or_else(|| {
            let mut parts = field.splitn(3, '.');
            let (list, _, row) = (parts.next()?, parts.next()?, parts.next()?);
            self.repeats.iter().any(|r| r.field == list).then(|| self.fields.get(&format!("{list}.*.{row}")))?
        })
    }

    /// The repeated rows: each item's, in the list's order, as (path, spoken label, kind).
    pub fn more(&self, v: &Map<String, Value>) -> Vec<(String, String, Kind)> {
        let mut out = Vec::new();
        for r in &self.repeats {
            let items = v.get(r.field).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            for (at, item) in items.iter().enumerate() {
                let Some(key) = item.get(&r.key).and_then(Value::as_str).filter(|k| ui_tree::plain(k)) else {
                    continue;
                };
                for row in &r.rows {
                    let (Some(f), Node::Number { kind, .. } | Node::Slider { kind, .. }) = (row.field(), &row.kind)
                    else {
                        continue;
                    };
                    let mut args = row.label_args.clone();
                    args.push((r.key.clone(), key.to_owned()));
                    args.push(("place".into(), (at + 1).to_string()));
                    let label = row.label.as_deref().map_or_else(String::new, |l| self.strings.fill(l, &args));
                    out.push((format!("{}.{key}.{f}", r.field), label, num_kind(*kind)));
                }
            }
        }
        out
    }

    pub fn applies(&self, field: &str, v: &Map<String, Value>) -> bool {
        self.node(field).is_none_or(|n| n.shown(&self.with_defaults(v)))
    }

    pub fn label(&self, field: &str, v: &Map<String, Value>) -> Option<&'static str> {
        let n = self.node(field)?;
        let values = self.with_defaults(v);
        n.label_when.iter().find(|(c, _)| c.holds(&values)).map(|(_, l)| text(self.strings.t(l)))
    }

    pub fn picks(&self, kind: PickKind) -> bool {
        self.aim(kind).is_some()
    }

    fn target(&self, pick: PickKind) -> Option<&'static str> {
        self.aim(pick).map(|t| t.field)
    }

    fn aim(&self, pick: PickKind) -> Option<&Aim> {
        self.targets.iter().find(|t| t.pick == pick)
    }

    /// A picked face carries its body, the one the feature is built on, so faces of a second body are refused.
    /// Another body picked whole lets go of the faces on the first.
    pub fn placed(&self, f: &mut Map<String, Value>, field: &str, value: &Value) -> Result<(), &'static str> {
        let (Some(faces), Some(body)) = (self.target(PickKind::Face), self.target(PickKind::Body)) else {
            return Ok(());
        };
        if field == faces {
            let Some(b) = value.get("body") else { return Ok(()) };
            if !blank(f.get(faces)) && f.get(body).is_some_and(|x| x != b) {
                return Err(self.one_body);
            }
            f.insert(body.into(), b.clone());
        } else if field == body && f.get(body) != Some(value) {
            f.remove(faces);
        }
        Ok(())
    }

    pub fn absent(&self, field: &str) -> Option<f64> {
        let n = self.node(field)?;
        matches!(n.kind, Node::Number { .. } | Node::Slider { .. }).then(|| n.default.as_ref()?.as_f64())?
    }

    pub fn rule(&self, field: &str) -> Rule {
        match self.node(field).map(|n| &n.kind) {
            Some(
                Node::Number { kind, min, max, step, positive, .. }
                | Node::Slider { kind, min, max, step, positive, .. },
            ) => Rule {
                positive: *positive,
                at_least: *min,
                at_most: *max,
                integer: *kind == NumKind::Count && *step == Some(1.),
            },
            _ => Rule::default(),
        }
    }

    /// A picked target that still holds fewer picks than its `min`.
    fn lacking(&self, f: &Map<String, Value>) -> Option<&Aim> {
        self.targets.iter().find(|t| t.short_in(f))
    }

    pub fn lacks(&self, f: &Map<String, Value>, field: &str) -> bool {
        self.targets.iter().any(|t| t.field == field && t.short_in(f))
    }

    /// Short while every target that may not stay empty is empty, saying the first one's `hint`; then while a target
    /// holds fewer picks than its `min`; then while the `waitsFor` list is empty, when the form says what to tell; then
    /// while a repeated row that must be above zero is not.
    pub fn short(&self, f: &Map<String, Value>) -> Option<String> {
        let mut needed = self.targets.iter().filter(|t| !t.optional).peekable();
        if let Some(first) = needed.peek().map(|t| t.hint) {
            if needed.all(|t| blank(f.get(t.field))) {
                return Some(first.unwrap_or(self.pick_target).to_owned());
            }
        }
        if let Some(t) = self.lacking(f) {
            return Some(t.hint.unwrap_or(self.pick_target).to_owned());
        }
        if let (Some(w), Some(hint)) = (self.waits_for, self.waits_hint) {
            if blank(f.get(w)) {
                return Some(hint.to_owned());
            }
        }
        self.more(f).into_iter().find_map(|(path, label, _)| {
            let rule = self.rule(&path);
            let x = self.repeat_value(f, &path)?;
            rule.positive.then(|| crate::inspector::value_problem(&label, rule, x)).flatten()
        })
    }

    /// The number a repeated row `<list>.<key>.<row>` holds, None for a bound or missing one.
    fn repeat_value(&self, f: &Map<String, Value>, path: &str) -> Option<f64> {
        let mut parts = path.splitn(3, '.');
        let (list, key, row) = (parts.next()?, parts.next()?, parts.next()?);
        let r = self.repeats.iter().find(|r| r.field == list)?;
        let items = f.get(list)?.as_array()?;
        items.iter().find(|i| i.get(&r.key).and_then(Value::as_str) == Some(key))?.get(row)?.as_f64()
    }

    /// A step of the form's type that lacks picks its `min` asks for or whose `waitsFor` list is still empty, which
    /// cannot build yet.
    pub fn waiting(&self, f: &Map<String, Value>) -> bool {
        f.get("type").and_then(Value::as_str) == Some(self.ty)
            && (self.lacking(f).is_some() || self.waits_for.is_some_and(|w| blank(f.get(w))))
    }

    /// Whether a step that has its picks now shows the repeated rows of places a click in the view adds.
    pub fn placing(&self, f: &Map<String, Value>) -> bool {
        let v = self.with_defaults(f);
        let mut rows = self.repeats.iter().flat_map(|r| &r.rows);
        rows.any(|n| n.visible_when.is_some() && n.shown(&v)) && self.short(f).is_none()
    }

    /// The tool's start with the form's defaults: the faces picked on the first body they reach, else the first body
    /// picked, which is then taken whole.
    pub fn start(&self, sel: &Selection) -> Start {
        let mut feature = Map::new();
        feature.insert("type".into(), json!(self.ty));
        let mut need = Vec::new();
        feature.extend(self.defaults.clone());
        for (field, view) in &self.from_view {
            match view {
                View::BuildDirection => feature.insert((*field).into(), json!(BUILD_DIRECTION.with(|d| d.get()))),
            };
        }
        let bodies = crate::tools::bodies(sel);
        if let Some(aim) = self.aim(PickKind::Body).filter(|a| a.many) {
            if !bodies.is_empty() {
                feature.insert(aim.field.into(), json!(bodies));
            }
            if !aim.optional && bodies.is_empty() {
                need.push(Target { field: aim.field, kind: PickKind::Body, many: true });
            }
            return Start { feature: Value::Object(feature), need };
        }
        let body = bodies.into_iter().next();
        let body_field = self.target(PickKind::Body);
        if let Some(field) = self.target(PickKind::Face) {
            let faces: Vec<Value> = sel
                .of(PickKind::Face)
                .into_iter()
                .filter(|p| body_field.is_none() || p.body() == body.as_deref())
                .filter_map(Pick::selector)
                .collect();
            let faces_picked = !faces.is_empty();
            if faces_picked {
                let one = self.stands_alone && self.aim(PickKind::Face).is_some_and(|a| a.one);
                let value = if one { faces.into_iter().next().unwrap_or_default() } else { Value::Array(faces) };
                feature.insert(field.into(), value);
            }
            if faces_picked || body.is_none() || body_field.is_none() {
                need.push(Target { field, kind: PickKind::Face, many: true });
            }
        }
        if let Some(field) = body_field {
            match &body {
                Some(b) => {
                    feature.insert(field.into(), json!(b));
                }
                None if self.target(PickKind::Face).is_none()
                    && !self.aim(PickKind::Body).is_some_and(|a| a.optional) =>
                {
                    need.push(Target { field, kind: PickKind::Body, many: false })
                }
                None => {}
            }
        }
        if let Some(field) = self.target(PickKind::Edge) {
            let edges: Vec<Value> = sel.of(PickKind::Edge).into_iter().filter_map(Pick::selector).collect();
            if !edges.is_empty() {
                feature.insert(field.into(), Value::Array(edges));
            }
            need.push(Target { field, kind: PickKind::Edge, many: true });
        }
        if self.stands_alone {
            need.clear();
        }
        Start { feature: Value::Object(feature), need }
    }

    /// Whether a tool start on this document can build at all: a form that picks on bodies needs one, unless it stands
    /// alone or its bodies are optional and it builds from its own `waitsFor` items.
    pub fn needs_body(&self) -> bool {
        if self.stands_alone {
            return false;
        }
        self.targets.iter().any(|t| !t.optional) || (!self.targets.is_empty() && self.waits_for.is_none())
    }
}

/// A feature type names a file under ui/, so it is plain.
pub fn type_ok(ty: &str) -> bool {
    !ty.is_empty() && ty.len() <= 64 && ty.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn num_kind(k: NumKind) -> Kind {
    match k {
        NumKind::Length => Kind::Length,
        NumKind::Angle => Kind::Angle,
        NumKind::Count => Kind::Count,
    }
}

fn collect<'a>(n: &'a ui_tree::Node, out: &mut Vec<&'a ui_tree::Node>) {
    if n.field().is_some() {
        out.push(n);
    }
    for c in n.children() {
        collect(c, out);
    }
}

/// Reads one form. `name` is the tool's name, the label of the tree's root.
pub fn build(ty: &str, tree: ui_tree::Node, meta: Meta, strings: Strings) -> Result<FeatureKind, String> {
    if !type_ok(ty) {
        return Err(format!("`{ty}` is not a plain feature type"));
    }
    let ty = text(ty);
    let meta_glyph = meta.glyph.clone();
    let t = |k: &str| text(strings.t(k));
    let name = tree.label.as_deref().map(t).ok_or_else(|| format!("ui/{ty}.json: the root needs a `label`"))?;
    let mut nodes = Vec::new();
    collect(&tree, &mut nodes);
    let (mut nums, mut choices, mut toggles, mut files, mut targets, mut picks) =
        (vec![], vec![], vec![], vec![], vec![], vec![]);
    let mut defaults = Map::new();
    let mut fields = BTreeMap::new();
    for n in &nodes {
        let field = text(n.field().unwrap_or_default());
        let label = n.label.as_deref().map(t).unwrap_or_default();
        if fields.insert(field.to_owned(), (*n).clone()).is_some() {
            return Err(format!("ui/{ty}.json: the field `{field}` is used twice"));
        }
        if let Some(d) = &n.default {
            defaults.insert(field.into(), d.clone());
        }
        match &n.kind {
            Node::Number { kind, .. } | Node::Slider { kind, .. } => nums.push((field, label, num_kind(*kind))),
            Node::Choice { options, .. } => {
                let opts = options
                    .iter()
                    .map(|(v, l)| v.as_str().map(|v| (text(v), t(l))))
                    .collect::<Option<Vec<Opt>>>()
                    .ok_or_else(|| format!("ui/{ty}.json: `{field}` has an option that is not a string"))?;
                let fallback = n.default.as_ref().and_then(Value::as_str).map_or(opts[0].0, text);
                choices.push(ChoiceField { field, label, options: leak(opts), fallback });
            }
            Node::Toggle { .. } => {
                toggles.push(ToggleField {
                    field,
                    label,
                    fallback: n.default.as_ref().and_then(Value::as_bool).unwrap_or(false),
                });
            }
            Node::File { filter, filter_name, .. } => {
                let exts = leak(filter.iter().map(|e| text(e)).collect());
                files.push(FileField { field, label, filter: (filter_name.as_deref().map_or(label, t), exts) });
            }
            Node::Target { pick, empty, min, max, hint, .. } => {
                let (kind, p) = match pick.as_str() {
                    "bodies" => (TargetKind::Body, PickKind::Body),
                    "edges" => (TargetKind::Edge, PickKind::Edge),
                    _ => (TargetKind::Face, PickKind::Face),
                };
                if picks.iter().any(|a: &Aim| a.pick == p) {
                    return Err(format!("ui/{ty}.json: two targets pick {pick}"));
                }
                picks.push(Aim {
                    field,
                    pick: p,
                    optional: *min == Some(0.),
                    many: p == PickKind::Body && max.is_some_and(|m| m > 1.),
                    one: *max == Some(1.),
                    least: min.map_or(1, |m| m.max(1.) as usize),
                    hint: hint.as_deref().map(t),
                });
                let when_empty = empty.as_deref().map(t);
                targets.push(TargetField { field, label, kind, region: false, when_empty, also_reads: None });
            }
            _ => {}
        }
    }
    let mut repeats = Vec::new();
    let mut found = Vec::new();
    tree.repeats(&mut found);
    for n in found {
        let Node::Repeat { field, key, children } = &n.kind else { continue };
        if fields.contains_key(field) || repeats.iter().any(|r: &Repeat| r.field == field) {
            return Err(format!("ui/{ty}.json: the field `{field}` is used twice"));
        }
        for c in children {
            let path = format!("{field}.*.{}", c.field().unwrap_or_default());
            if fields.insert(path.clone(), c.clone()).is_some() {
                return Err(format!("ui/{ty}.json: the field `{path}` is used twice"));
            }
        }
        if let Some(d) = &n.default {
            defaults.insert(field.clone(), d.clone());
        }
        repeats.push(Repeat { field: text(field), key: key.clone(), rows: children.clone() });
    }
    if picks.iter().any(|a| a.many) && picks.iter().any(|a| a.pick == PickKind::Face) {
        return Err(format!("ui/{ty}.json: a bodies target taking many bodies cannot sit beside a faces target"));
    }
    if meta.stands_alone && picks.iter().any(|a| !a.optional) {
        return Err(format!("ui/{ty}.json: form.standsAlone needs every target to have `min` 0"));
    }
    let mut from_view = Vec::new();
    for (field, view) in meta.from_view {
        if !matches!(fields.get(&field).map(|n| &n.kind), Some(Node::Choice { .. })) {
            return Err(format!("ui/{ty}.json: form.fromView names `{field}`, which is not a choice"));
        }
        from_view.push((text(&field), view));
    }
    let waits_for = match meta.waits_for {
        Some(f) if repeats.iter().any(|r| r.field == f) => Some(text(&f)),
        Some(f) => return Err(format!("ui/{ty}.json: form.waitsFor names `{f}`, which is not a repeated list")),
        None => None,
    };
    let waits_hint = meta.waits_hint.as_deref().map(|k| text(strings.t(k)));
    let one_body = text(&crate::i18n::tr!("plugins.form.oneBody", name = name));
    let pick_target = text(&crate::i18n::tr!("plugins.form.pickTarget", name = name));
    let form: &'static Form = Box::leak(Box::new(Form {
        ty,
        fields,
        repeats,
        defaults,
        strings,
        targets: picks,
        one_body,
        pick_target,
        at_once: meta.at_once,
        from_view,
        reopens: meta.reopens,
        stands_alone: meta.stands_alone,
        waits_for,
        waits_hint,
        tool: Tool { id: ty, label: name, start: no_start },
    }));
    Ok(FeatureKind {
        ty,
        glyph: text(&meta_glyph.unwrap_or_else(|| format!("{ty}/{ty}"))),
        name,
        nums: leak(nums),
        more: |_| Vec::new(),
        choices: leak(choices),
        toggles: leak(toggles),
        files: leak(files),
        targets: leak(targets),
        applies: |_, _| true,
        label: |_, _| None,
        placed: |_, _, _| Ok(()),
        absent: |_| None,
        rule: |_| Rule::default(),
        short: |_| None,
        form: Some(form),
    })
}

/// Reads `ui/<type>.json` beside a package for each feature type it declares and has a form for.
pub fn read(dir: &Path, feature_types: &[String], lang: &str) -> Vec<Result<FeatureKind, String>> {
    let mut out = Vec::new();
    let icons = super::icons::Own::read(dir);
    for ty in feature_types {
        if !type_ok(ty) {
            continue;
        }
        let path = dir.join("ui").join(format!("{ty}.json"));
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if meta.len() > ui_tree::MAX_TREE_BYTES as u64 {
            out.push(Err(format!("ui/{ty}.json is over {} bytes", ui_tree::MAX_TREE_BYTES)));
            continue;
        }
        let json = match std::fs::read_to_string(&path) {
            Ok(j) => j,
            Err(e) => {
                out.push(Err(format!("ui/{ty}.json: {e}")));
                continue;
            }
        };
        let source = format!("{lang}\n{}\n{json}", icons.folder());
        if kind(ty).is_some() && SOURCES.lock().unwrap_or_else(|e| e.into_inner()).get(ty) == Some(&source) {
            continue;
        }
        let tree = parse(&json).map_err(|e| format!("ui/{ty}.json: {e}"));
        let built = tree.and_then(|(tree, mut meta)| {
            let ships = |name: &str| crate::assets::ships(&crate::ui::icon_path(name));
            meta.glyph = icons
                .glyph(meta.glyph.as_deref(), ty)
                .or(meta.glyph.filter(|g| ships(g)))
                .or_else(|| (!ships(&format!("{ty}/{ty}"))).then(|| super::icons::GENERIC.to_owned()));
            build(ty, tree, meta, Strings::read(dir, lang))
        });
        if built.is_ok() {
            SOURCES.lock().unwrap_or_else(|e| e.into_inner()).insert(ty.clone(), source);
        }
        out.push(built);
    }
    out
}

/// Holds a package's form, in place of one read before.
pub fn register(kind: FeatureKind) {
    let mut forms = FORMS.lock().unwrap_or_else(|e| e.into_inner());
    forms.retain(|k| k.ty != kind.ty);
    forms.push(Box::leak(Box::new(kind)));
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

/// Drops the form of a type no package describes any more.
pub fn forget(ty: &str) {
    let mut forms = FORMS.lock().unwrap_or_else(|e| e.into_inner());
    let held = forms.len();
    forms.retain(|k| k.ty != ty);
    if forms.len() < held {
        CHANGES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Whether a package holds a file with the form of `ty`.
pub fn describes(dir: &Path, ty: &str) -> bool {
    type_ok(ty) && dir.join("ui").join(format!("{ty}.json")).is_file()
}

/// Goes up with every form held or dropped, since a step keeps the name and icon it was read with.
pub fn changes() -> u64 {
    CHANGES.load(Ordering::Relaxed)
}

pub fn kind(ty: &str) -> Option<&'static FeatureKind> {
    FORMS.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().find(|k| k.ty == ty)
}

pub fn form(ty: &str) -> Option<&'static Form> {
    kind(ty).and_then(|k| k.form)
}
