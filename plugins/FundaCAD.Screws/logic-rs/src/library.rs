//! The Library panel's state and tree, kept apart from the host calls so the app's tests can drive it natively.

use serde_json::{json, Value};

use crate::catalogue::{self as cat, Catalogue, ItemChoice, CATEGORY_ORDER};
use crate::search::{category_label, drive_label, Search};
use crate::words::Words;
use crate::GENERATOR;

pub const SURFACE: &str = "library";
/// The ids of the lists of sizes, one a family.
pub const SIZES: &str = "sizes:";
const ALL: &str = "";

pub struct Library {
    pub cat: Catalogue,
    pub words: Words,
    finder: Search,
    /// The kind the list shows, `ALL` for every one.
    pub category: String,
    pub search: String,
    /// The kind to come back to once the search is cleared.
    before: Option<String>,
    pub choice: ItemChoice,
    pub busy: bool,
    /// The spec of a fastener in the document, shown in place of the catalogue after its body menu row.
    pub document: Option<Value>,
}

fn choice(id: &str, label: &str, options: Vec<(String, String)>, now: &str) -> Value {
    let options: Vec<Value> =
        options.into_iter().map(|(value, label)| json!({"value": value, "label": label})).collect();
    json!({"type": "choice", "id": id, "label": label, "field": id, "value": now, "options": options,
           "caption": false})
}

fn row(id: &str, kids: Vec<Value>) -> Value {
    json!({"type": "row", "id": id, "children": kids})
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn units(spec: &Value) -> &str {
    spec.get("units").and_then(Value::as_str).unwrap_or("mm")
}

fn at(spec: &Value, path: &str) -> Option<f64> {
    spec.pointer(path).and_then(Value::as_f64)
}

fn long(v: f64, inch: bool) -> String {
    if inch {
        format!("{}\"", cat::format_inch(v))
    } else {
        cat::js_number(v)
    }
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

/// The sizes that tell one fastener from the next, on one line.
fn dimensions(spec: &Value, words: &Words) -> String {
    let u = units(spec);
    let sizes = |paths: &[&str]| {
        let n: Vec<String> =
            paths.iter().filter_map(|p| at(spec, p)).map(|v| cat::js_number((v * 1e3).round() / 1e3)).collect();
        (!n.is_empty()).then(|| format!("{} {u}", n.join(" x ")))
    };
    let part = |key: &str, text: Option<String>| text.map(|t| format!("{} {t}", words.t(key)));
    let drive = spec.pointer("/drive/type").and_then(Value::as_str).unwrap_or("none");
    let number = at(spec, "/drive/number").and_then(|n| {
        let (_, prefix) = cat::DRIVE_PREFIX.iter().find(|(k, _)| *k == drive)?;
        Some(format!("{prefix}{n}"))
    });
    let threaded = at(spec, "/thread/length").filter(|t| at(spec, "/length").is_some_and(|l| *t < l - 1e-9));
    let parts = [
        part("part.head", sizes(&["/head/diameter", "/head/acrossFlats", "/head/height"])),
        part("part.drive", number.or_else(|| sizes(&["/drive/size"])).filter(|_| drive != "none")),
        part("part.shoulder", sizes(&["/shoulder/diameter"])),
        part("spec.threadLength", threaded.and_then(|_| sizes(&["/thread/length"]))),
        part("part.nut", sizes(&["/nut/acrossFlats", "/nut/height"])),
        part("part.washer", sizes(&["/washer/inner", "/washer/outer", "/washer/thickness"])),
        part("part.insert", sizes(&["/insert/outer", "/insert/length"])),
        part("spec.holeForPrinting", sizes(&["/info/hole"])),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(words.t("spec.listSeparator"))
}

/// The preview of `spec`: its plain body, which the engine makes at once, with the thread drawn on it.
fn preview(spec: &Value, drag: bool) -> Value {
    let mm = if units(spec) == "in" { 25.4 } else { 1.0 };
    let n = |path: &str| at(spec, path).unwrap_or(0.0) * mm;
    let (long, cut) = (n("/length"), n("/thread/length"));
    let reach = match spec.get("kind").and_then(Value::as_str).unwrap_or_default() {
        "screw" => Some((-long, cut - long)),
        "shoulderScrew" => Some((-long - cut, -long)),
        "nut" => Some((-n("/nut/height"), n("/nut/height"))),
        "insert" => Some((-n("/insert/length"), n("/insert/length"))),
        _ => None,
    };
    let (diameter, pitch) = (n("/thread/diameter"), n("/thread/pitch"));
    let left = spec.pointer("/thread/hand").and_then(Value::as_str) == Some("left");
    let threads: Vec<Value> = reach
        .filter(|_| diameter > 0.0 && pitch > 0.0)
        .map(|(from, to)| json!({"diameter": diameter, "pitch": pitch, "from": from, "to": to, "left": left}))
        .into_iter()
        .collect();
    let mut plain = spec.clone();
    if let Some(t) = plain.get_mut("thread").filter(|t| t.is_object()) {
        t["modelled"] = json!(false);
    }
    json!({
        "type": "shape", "id": "preview", "label": spec.get("name").and_then(Value::as_str).unwrap_or_default(),
        "generator": GENERATOR, "params": plain, "threads": threads, "drag": drag,
    })
}

impl Library {
    pub fn new(cat: Catalogue, locale: &str) -> Library {
        let words = Words::new(locale);
        let mut l = Library {
            finder: Search::new(&cat, &words),
            cat,
            words,
            category: String::new(),
            search: String::new(),
            before: None,
            choice: ItemChoice::default(),
            busy: false,
            document: None,
        };
        l.pick_category(CATEGORY_ORDER[0]);
        l
    }

    pub fn speak(&mut self, locale: &str) {
        self.words = Words::new(locale);
        self.finder = Search::new(&self.cat, &self.words);
    }

    pub fn pick_category(&mut self, category: &str) {
        self.category = category.to_owned();
        self.before = None;
        let shown = |f: &&Value| category == ALL || cat::category(f) == category;
        if self.cat.family(&self.choice.family).as_ref().is_some_and(shown) {
            return;
        }
        let first = self.cat.families().iter().find(shown).map(|f| cat::family_id(f).to_owned());
        if let Some(id) = first {
            self.pick_family(&id);
        }
    }

    pub fn pick_family(&mut self, id: &str) {
        let Some(f) = self.cat.family(id) else { return };
        let sizes = cat::sizes(f);
        // The size kept when the new family has it, so M5 stays M5 across families.
        let size = sizes.iter().find(|s| **s == self.choice.size).or(sizes.first()).map(|s| s.to_string());
        self.choice = ItemChoice {
            family: id.to_owned(),
            size: size.unwrap_or_default(),
            modelled: self.choice.modelled,
            left: self.choice.left,
            ..Default::default()
        };
        self.settle_length(None);
    }

    pub fn settle_length(&mut self, want: Option<f64>) {
        let Some(f) = self.cat.family(&self.choice.family) else { return };
        let ls = cat::lengths(&self.cat, f, &self.choice.size);
        let offered = |l: &f64| ls.iter().any(|x| same(*x, *l));
        let keep = want.filter(offered).or(self.choice.length.filter(offered));
        self.choice.length = keep.or_else(|| ls.get(ls.len() / 3).copied());
    }

    /// A search looks in every kind, so the kind it left stands again once it is cleared.
    fn look_for(&mut self, typed: &str) {
        let (was, now) = (!self.search.trim().is_empty(), !typed.trim().is_empty());
        self.search = typed.to_owned();
        if now && !was {
            self.before = Some(std::mem::take(&mut self.category));
        } else if was && !now {
            if let Some(k) = self.before.take() {
                self.category = k;
            }
        }
    }

    /// A dragged row lands as the panel shows it, so one that is chosen already keeps its length and pitch.
    pub fn drop_row(&mut self, row: &str) {
        if row.split_once('|') != Some((self.choice.family.as_str(), self.choice.size.as_str())) {
            self.pick_row(row);
        }
    }

    /// A row of the list, `family|size`, at the length a search such as M4x20 asks for.
    pub fn pick_row(&mut self, row: &str) {
        let Some((family, size)) = row.split_once('|') else { return };
        if self.cat.family(family).is_none_or(|f| !cat::sizes(f).contains(&size)) {
            return;
        }
        if self.choice.family != family {
            self.pick_family(family);
        }
        if self.choice.size != size {
            self.choice.size = size.to_owned();
            self.choice.pitch = None;
        }
        let asked = self.finder.after_size(&self.search);
        self.settle_length(asked);
        let Some(f) = self.cat.family(family) else { return };
        let pitches = cat::pitches(&self.cat, f, size);
        if let Some(p) = pitches.iter().find(|p| asked.is_some_and(|a| same(a, **p) && self.choice.length != Some(a))) {
            self.choice.pitch = Some(*p);
        }
    }

    /// A value changed on the panel, by its node.
    pub fn pick(&mut self, node: &str, value: &str) {
        let num = value.parse::<f64>().ok();
        match node {
            "search" => self.look_for(value),
            "category" => self.pick_category(value),
            "length" => self.settle_length(num),
            "drive" => self.choice.drive = Some(value.to_owned()),
            "pitch" => self.choice.pitch = num,
            "thread" => self.choice.modelled = value == "modelled",
            "hand" => self.choice.left = value == "left",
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
                preview(spec, false),
                json!({"type": "label", "id": "name", "text": name}),
                json!({"type": "summary", "id": "spec", "rows": rows}),
                json!({"type": "button", "id": "catalogue", "label": "panel.catalogue"}),
            ];
            return json!({"type": "column", "id": "root", "label": "panel.title", "children": kids});
        }
        let mut kids = Vec::new();
        match self.spec() {
            Ok(spec) => {
                let name = spec.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
                kids.push(preview(&spec, !self.busy));
                kids.push(json!({"type": "label", "id": "name", "text": &name}));
                kids.push(json!({"type": "help", "id": "sizes", "text": dimensions(&spec, &self.words)}));
                kids.extend(self.options());
                let label = if self.busy { "panel.insertBusy" } else { "panel.insert" };
                kids.push(json!({
                    "type": "button", "id": "insert", "label": label, "style": "primary", "enabled": !self.busy,
                    "place": true, "drag": true, "dragLabel": name,
                }));
            }
            Err(e) => kids.push(json!({"type": "label", "id": "problem", "text": e, "tone": "warn"})),
        }
        kids.push(json!({"type": "text", "id": "search", "label": "panel.searchPlaceholder", "field": "search",
                         "search": true, "value": self.search}));
        let present = CATEGORY_ORDER.into_iter().filter(|k| self.cat.families().iter().any(|f| cat::category(f) == *k));
        let kinds = std::iter::once((ALL.to_owned(), "filter.allKinds".to_owned()))
            .chain(present.map(|k| (k.to_owned(), category_label(k).to_owned())))
            .collect();
        kids.push(choice("category", "field.kind", kinds, &self.category));
        kids.push(json!({"type": "column", "id": "list", "scroll": true, "children": self.list()}));
        json!({"type": "column", "id": "root", "label": "panel.title", "children": kids})
    }

    /// What the chosen size comes in, each row left out when there is nothing to choose.
    fn options(&self) -> Vec<Value> {
        let c = &self.cat;
        let Some(f) = c.family(&self.choice.family) else { return Vec::new() };
        let inch = cat::units(c, f) == "in";
        let mut first = Vec::new();
        let lengths = cat::lengths(c, f, &self.choice.size);
        if lengths.len() > 1 {
            let now = self.choice.length.map(|l| format!("{l}")).unwrap_or_default();
            let text = |l: f64| if inch { long(l, true) } else { format!("{} mm", cat::js_number(l)) };
            first.push(choice(
                "length",
                "field.length",
                lengths.iter().map(|l| (format!("{l}"), text(*l))).collect(),
                &now,
            ));
        }
        let pitches = cat::pitches(c, f, &self.choice.size);
        if pitches.len() > 1 {
            let now = self.choice.pitch.or(pitches.first().copied()).map(|p| format!("{p}")).unwrap_or_default();
            let text = |i: usize, p: f64| {
                if inch {
                    return cat::designation(c, f, &self.choice.size, p);
                }
                let key = if i == 0 { "pitch.coarse" } else { "pitch.fine" };
                self.words.fill(key, "pitch", &cat::js_number(p))
            };
            let options = pitches.iter().enumerate().map(|(i, p)| (format!("{p}"), text(i, *p))).collect();
            first.push(choice("pitch", "field.pitch", options, &now));
        }
        let drives = cat::drives(f);
        let mut out = Vec::new();
        if !first.is_empty() {
            out.push(row("cut", first));
        }
        if drives.len() > 1 {
            let now = self.choice.drive.clone().or(drives.first().cloned()).unwrap_or_default();
            out.push(choice(
                "drive",
                "field.drive",
                drives.iter().map(|d| (d.clone(), drive_label(d).to_owned())).collect(),
                &now,
            ));
        }
        if cat::kind(f) != "washer" {
            let thread =
                vec![("plain".into(), "option.simplified".into()), ("modelled".into(), "option.modelledHelix".into())];
            let modelled = self.choice.modelled;
            out.push(choice("thread", "field.thread", thread, if modelled { "modelled" } else { "plain" }));
            if modelled {
                let hands =
                    vec![("right".into(), "option.rightHand".into()), ("left".into(), "option.leftHand".into())];
                out.push(choice("hand", "field.hand", hands, if self.choice.left { "left" } else { "right" }));
            }
        }
        out
    }

    fn list(&self) -> Vec<Value> {
        let c = &self.cat;
        let mut out = Vec::new();
        for (i, f) in c.families().iter().enumerate() {
            if self.category != ALL && cat::category(f) != self.category {
                continue;
            }
            let sizes = self.finder.sizes(c, i, &self.search);
            if sizes.is_empty() {
                continue;
            }
            let id = cat::family_id(f);
            let inch = cat::units(c, f) == "in";
            let items: Vec<Value> = sizes
                .iter()
                .map(|s| {
                    let mut item = json!({"id": format!("{id}|{s}"), "label": s});
                    let ls = cat::lengths(c, f, s);
                    if let (Some(from), Some(to)) = (ls.first(), ls.last()) {
                        item["detail"] = json!("panel.rangeLength");
                        item["labelArgs"] = json!({"from": long(*from, inch), "to": long(*to, inch)});
                    }
                    item
                })
                .collect();
            let head = vec![
                json!({"type": "label", "id": format!("name:{id}"), "text": format!("family.{id}")}),
                json!({"type": "label", "id": format!("standard:{id}"), "text": cat::standard(f), "tone": "dim"}),
            ];
            out.push(row(&format!("head:{id}"), head));
            let mut list = json!({"type": "list", "id": format!("{SIZES}{id}"), "items": items, "drag": !self.busy});
            if self.choice.family == id {
                list["selected"] = json!(format!("{id}|{}", self.choice.size));
            }
            out.push(list);
        }
        if out.is_empty() {
            out.push(json!({"type": "label", "id": "none", "text": "panel.noMatches", "tone": "dim"}));
        }
        out
    }
}
