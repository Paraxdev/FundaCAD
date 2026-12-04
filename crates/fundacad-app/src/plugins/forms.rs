//! Feature forms a package describes in `ui/<featureType>.json` (plugins-v2 migration slice 6), read into the same
//! FeatureKind a compiled in plugin gives: its rows, which apply and what they are called, the values they take, and
//! the tool that starts one on what is picked. The texts are the package's own, read in the language of the run.

#[cfg(test)]
#[path = "forms_tests.rs"]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use super::features::{FeatureKind, FileField};
use super::ui_tree::{self, Kind as Node, NumKind, Strings};
use crate::inspector::{ChoiceField, Kind, Opt, Rule, TargetField, TargetKind, ToggleField};
use crate::selection::{Pick, PickKind, Selection};
use crate::tools::{Start, Target, Tool};

static FORMS: Mutex<Vec<&'static FeatureKind>> = Mutex::new(Vec::new());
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
    defaults: Map<String, Value>,
    strings: Strings,
    /// (field, what it picks), in the order of the tree.
    targets: Vec<(&'static str, PickKind)>,
    one_body: &'static str,
    pick_target: &'static str,
    pub tool: Tool,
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

    pub fn applies(&self, field: &str, v: &Map<String, Value>) -> bool {
        self.fields.get(field).is_none_or(|n| n.shown(&self.with_defaults(v)))
    }

    pub fn label(&self, field: &str, v: &Map<String, Value>) -> Option<&'static str> {
        let n = self.fields.get(field)?;
        let values = self.with_defaults(v);
        n.label_when.iter().find(|(c, _)| c.holds(&values)).map(|(_, l)| text(self.strings.t(l)))
    }

    fn target(&self, pick: PickKind) -> Option<&'static str> {
        self.targets.iter().find(|t| t.1 == pick).map(|t| t.0)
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
        let n = self.fields.get(field)?;
        matches!(n.kind, Node::Number { .. } | Node::Slider { .. }).then(|| n.default.as_ref()?.as_f64())?
    }

    pub fn rule(&self, field: &str) -> Rule {
        match self.fields.get(field).map(|n| &n.kind) {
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

    pub fn short(&self, f: &Map<String, Value>) -> Option<&'static str> {
        (!self.targets.is_empty() && self.targets.iter().all(|t| blank(f.get(t.0)))).then_some(self.pick_target)
    }

    /// The tool's start with the form's defaults: the faces picked on the first body they reach, else the first body
    /// picked, which is then taken whole.
    pub fn start(&self, sel: &Selection) -> Start {
        let mut feature = Map::new();
        feature.insert("type".into(), json!(self.ty));
        feature.extend(self.defaults.clone());
        let body = crate::tools::bodies(sel).into_iter().next();
        let body_field = self.target(PickKind::Body);
        let mut need = Vec::new();
        if let Some(field) = self.target(PickKind::Face) {
            let faces: Vec<Value> = sel
                .of(PickKind::Face)
                .into_iter()
                .filter(|p| body_field.is_none() || p.body() == body.as_deref())
                .filter_map(Pick::selector)
                .collect();
            let faces_picked = !faces.is_empty();
            if faces_picked {
                feature.insert(field.into(), Value::Array(faces));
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
                None if self.target(PickKind::Face).is_none() => {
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
        Start { feature: Value::Object(feature), need }
    }

    /// Whether a tool start on this document can build at all: a form that picks on bodies needs one.
    pub fn needs_body(&self) -> bool {
        !self.targets.is_empty()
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
pub fn build(ty: &str, tree: ui_tree::Node, strings: Strings) -> Result<FeatureKind, String> {
    if !type_ok(ty) {
        return Err(format!("`{ty}` is not a plain feature type"));
    }
    let ty = text(ty);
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
            Node::Target { pick, empty, .. } => {
                let (kind, p) = match pick.as_str() {
                    "bodies" => (TargetKind::Body, PickKind::Body),
                    "edges" => (TargetKind::Edge, PickKind::Edge),
                    _ => (TargetKind::Face, PickKind::Face),
                };
                if picks.iter().any(|(_, k)| *k == p) {
                    return Err(format!("ui/{ty}.json: two targets pick {pick}"));
                }
                picks.push((field, p));
                let when_empty = empty.as_deref().map(t);
                targets.push(TargetField { field, label, kind, region: false, when_empty, also_reads: None });
            }
            _ => {}
        }
    }
    let one_body = text(&crate::i18n::tr!("plugins.form.oneBody", name = name));
    let pick_target = text(&crate::i18n::tr!("plugins.form.pickTarget", name = name));
    let form: &'static Form = Box::leak(Box::new(Form {
        ty,
        fields,
        defaults,
        strings,
        targets: picks,
        one_body,
        pick_target,
        tool: Tool { id: ty, label: name, start: no_start },
    }));
    Ok(FeatureKind {
        ty,
        glyph: text(&format!("{ty}/{ty}")),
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
        let source = format!("{lang}\n{json}");
        if kind(ty).is_some() && SOURCES.lock().unwrap_or_else(|e| e.into_inner()).get(ty) == Some(&source) {
            continue;
        }
        let tree = ui_tree::parse(&json).map_err(|e| format!("ui/{ty}.json: {e}"));
        let built = tree.and_then(|tree| build(ty, tree, Strings::read(dir, lang)));
        if built.is_ok() {
            SOURCES.lock().unwrap_or_else(|e| e.into_inner()).insert(ty.clone(), source);
        }
        out.push(built);
    }
    out
}

/// Holds a package's form, in place of one read before. A type the app compiles in keeps its own.
pub fn register(kind: FeatureKind) -> Result<(), String> {
    if super::features::native(kind.ty).is_some() {
        return Err(format!("the feature type `{}` is the app's own", kind.ty));
    }
    let mut forms = FORMS.lock().unwrap_or_else(|e| e.into_inner());
    forms.retain(|k| k.ty != kind.ty);
    forms.push(Box::leak(Box::new(kind)));
    Ok(())
}

pub fn kind(ty: &str) -> Option<&'static FeatureKind> {
    FORMS.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().find(|k| k.ty == ty)
}

pub fn form(ty: &str) -> Option<&'static Form> {
    kind(ty).and_then(|k| k.form)
}
