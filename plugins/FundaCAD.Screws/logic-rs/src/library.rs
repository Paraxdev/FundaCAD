//! The Library panel's state and tree, kept apart from the host calls so the app's tests can drive it natively.

use serde_json::{json, Value};

use crate::catalogue::{self as cat, Catalogue, ItemChoice, CATEGORY_ORDER};

pub const SURFACE: &str = "library";

pub struct Library {
    pub cat: Catalogue,
    pub category: String,
    pub choice: ItemChoice,
    pub busy: bool,
    /// The spec of a fastener in the document, shown in place of the catalogue after its body menu row.
    pub document: Option<Value>,
}

fn chips(id: &str, label: &str, options: Vec<(String, String)>, now: &str) -> Value {
    let options: Vec<Value> =
        options.into_iter().map(|(label, value)| json!({"value": value, "label": label})).collect();
    // Only Length is captioned, the chips of the other rows say what they are.
    let caption = id == "length";
    json!({"type": "choice", "id": id, "label": label, "field": id, "style": "chips", "value": now, "options": options,
           "caption": caption})
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// The rows under the spec's name, as the native panel's spec_lines lists them.
pub fn spec_rows(spec: &Value) -> Vec<(&'static str, String)> {
    let u = spec.get("units").and_then(Value::as_str).unwrap_or("mm");
    let n = |v: &Value| v.as_f64().map(|x| format!("{} {u}", cat::js_number((x * 1e3).round() / 1e3)));
    let text = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_owned);
    let mut lines = vec![
        ("field.standard", text(spec.get("standard"))),
        ("field.type", text(spec.get("kind"))),
        ("field.thread", text(spec.pointer("/thread/designation"))),
        ("field.pitch", spec.pointer("/thread/pitch").and_then(n)),
        ("field.length", spec.get("length").and_then(n)),
        ("spec.threadLength", spec.pointer("/thread/length").and_then(n)),
    ];
    for part in ["head", "drive", "nut", "washer", "insert"] {
        if let Some(ty) = spec.pointer(&format!("/{part}/type")).and_then(Value::as_str) {
            lines.push(("field.part", Some(format!("{part} {ty}"))));
        }
    }
    lines.into_iter().filter_map(|(k, v)| Some((k, v?))).collect()
}

impl Library {
    pub fn new(cat: Catalogue) -> Library {
        let mut l =
            Library { cat, category: String::new(), choice: ItemChoice::default(), busy: false, document: None };
        l.pick_category(CATEGORY_ORDER[0]);
        l
    }

    pub fn pick_category(&mut self, category: &str) {
        self.category = category.to_owned();
        let first =
            self.cat.families().iter().find(|f| cat::category(f) == category).map(|f| cat::family_id(f).to_owned());
        if let Some(id) = first {
            self.pick_family(&id);
        }
    }

    pub fn pick_family(&mut self, id: &str) {
        let Some(f) = self.cat.family(id) else { return };
        let sizes = cat::sizes(f);
        // The size kept when the new family has it, so M5 stays M5 across families.
        let size = sizes.iter().find(|s| **s == self.choice.size).or(sizes.first()).map(|s| s.to_string());
        self.choice = ItemChoice { family: id.to_owned(), size: size.unwrap_or_default(), ..Default::default() };
        self.settle_length(None);
    }

    pub fn settle_length(&mut self, want: Option<f64>) {
        let Some(f) = self.cat.family(&self.choice.family) else { return };
        let ls = cat::lengths(&self.cat, f, &self.choice.size);
        let keep = want.or(self.choice.length).filter(|l| ls.iter().any(|x| same(*x, *l)));
        self.choice.length = keep.or_else(|| ls.get(ls.len() / 3).copied());
    }

    /// A chip picked on the panel, by its node and value.
    pub fn pick(&mut self, node: &str, value: &str) {
        let num = value.parse::<f64>().ok();
        match node {
            "category" => self.pick_category(value),
            "family" => self.pick_family(value),
            "size" => {
                self.choice.size = value.to_owned();
                self.choice.pitch = None;
                self.settle_length(None);
            }
            "length" => self.settle_length(num),
            "drive" => self.choice.drive = Some(value.to_owned()),
            "pitch" => self.choice.pitch = num,
            "thread" => self.choice.modelled = value == "modelled",
            _ => {}
        }
    }

    pub fn spec(&self) -> Result<Value, String> {
        cat::expand(&self.cat, &self.choice)
    }

    pub fn tree(&self) -> Value {
        if let Some(spec) = &self.document {
            let name = spec.get("name").and_then(Value::as_str).unwrap_or_default();
            let rows: Vec<Value> = spec_rows(spec).into_iter().map(|(k, v)| json!({"label": k, "value": v})).collect();
            let kids = [
                json!({"type": "label", "id": "name", "text": name}),
                json!({"type": "summary", "id": "spec", "rows": rows}),
                json!({"type": "button", "id": "catalogue", "label": "panel.catalogue"}),
            ];
            return json!({"type": "column", "id": "root", "label": "panel.title", "children": kids});
        }
        let c = &self.cat;
        let mut kids = Vec::new();
        let present = CATEGORY_ORDER
            .into_iter()
            .filter(|k| c.families().iter().any(|f| cat::category(f) == *k))
            .map(|k| (k.to_owned(), k.to_owned()))
            .collect();
        kids.push(chips("category", "field.kind", present, &self.category));
        let fams = c
            .families()
            .iter()
            .filter(|f| cat::category(f) == self.category)
            .map(|f| (format!("{} {}", cat::standard(f), cat::name(f)), cat::family_id(f).to_owned()))
            .collect();
        kids.push(chips("family", "field.standard", fams, &self.choice.family));
        if let Some(f) = c.family(&self.choice.family) {
            let sizes = cat::sizes(f).into_iter().map(|s| (s.to_owned(), s.to_owned())).collect();
            kids.push(chips("size", "field.size", sizes, &self.choice.size));
            let inch = cat::units(c, f) == "in";
            let lengths: Vec<(String, String)> = cat::lengths(c, f, &self.choice.size)
                .into_iter()
                .map(|l| (if inch { format!("{}\"", cat::format_inch(l)) } else { cat::js_number(l) }, format!("{l}")))
                .collect();
            if !lengths.is_empty() {
                let now = self.choice.length.map(|l| format!("{l}")).unwrap_or_default();
                kids.push(chips("length", "field.length", lengths, &now));
            }
            let drives = cat::drives(f);
            if drives.len() > 1 {
                let now = self.choice.drive.clone().or(drives.first().cloned()).unwrap_or_default();
                kids.push(chips("drive", "field.drive", drives.iter().map(|d| (d.clone(), d.clone())).collect(), &now));
            }
            let pitches = cat::pitches(c, f, &self.choice.size);
            if pitches.len() > 1 {
                let items =
                    pitches.iter().map(|p| (cat::designation(c, f, &self.choice.size, *p), format!("{p}"))).collect();
                let now = self.choice.pitch.or(pitches.first().copied()).map(|p| format!("{p}")).unwrap_or_default();
                kids.push(chips("pitch", "field.pitch", items, &now));
            }
            let thread = vec![("label.plain".into(), "plain".into()), ("thread.modelled".into(), "modelled".into())];
            kids.push(chips("thread", "field.thread", thread, if self.choice.modelled { "modelled" } else { "plain" }));
        }
        match self.spec() {
            Ok(spec) => {
                let name = spec.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
                let rows: Vec<Value> =
                    spec_rows(&spec).into_iter().map(|(k, v)| json!({"label": k, "value": v})).collect();
                kids.push(json!({"type": "label", "id": "name", "text": &name}));
                kids.push(json!({"type": "summary", "id": "spec", "rows": rows}));
                let label = if self.busy { "panel.insertBusy" } else { "panel.insert" };
                kids.push(json!({
                    "type": "button", "id": "insert", "label": label, "style": "primary", "enabled": !self.busy,
                    "drag": true, "dragLabel": name,
                }));
            }
            Err(e) => kids.push(json!({"type": "label", "id": "problem", "text": e, "tone": "warn"})),
        }
        json!({"type": "column", "id": "root", "label": "panel.title", "children": kids})
    }
}
