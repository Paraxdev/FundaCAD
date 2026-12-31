//! The declarative UI a package describes, the node table of docs/fc2/plugins-v2.md section 4: read from the JSON
//! that logic.wasm renders or a `ui/*.json` file holds, checked before the host draws any of it. A plugin chooses no
//! colours, sizes or fonts; every text is a key into its locales.

#[cfg(test)]
#[path = "ui_tree_tests.rs"]
mod tests;

pub mod draw;
mod entry;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

pub const MAX_NODES: usize = 2000;
pub const MAX_DEPTH: usize = 24;
pub const MAX_TEXT: usize = 4096;
pub const MAX_TREE_BYTES: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Dim,
    Warn,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumKind {
    Length,
    Angle,
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceStyle {
    Dropdown,
    Segmented,
    /// A wrapping row of chips, for long option lists such as sizes.
    Chips,
}

/// MAX_TEXT bounds each part, MAX_NODES counts each row.
#[derive(Clone, Debug, PartialEq)]
pub struct SummaryRow {
    /// A key into the plugin's locales.
    pub label: String,
    /// Data the plugin shows as it is, a pitch or a length.
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub detail: Option<String>,
    pub icon: Option<String>,
    /// What `{name}` in the label and the detail stands for, data and not a key.
    pub label_args: Vec<(String, String)>,
}

/// Conditions nest at most this deep and hold at most this many parts in all.
pub const MAX_COND_DEPTH: usize = 4;
pub const MAX_COND_PARTS: usize = 64;

/// A condition on other fields' values: one field is one of `is` and none of `not`, or `all` or `any` of a list.
#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    Field { field: String, is: Vec<Value>, not: Vec<Value> },
    All(Vec<Cond>),
    Any(Vec<Cond>),
}

impl Cond {
    pub fn holds(&self, values: &Map<String, Value>) -> bool {
        match self {
            Cond::Field { field, is, not } => {
                let v = values.get(field).unwrap_or(&Value::Null);
                (is.is_empty() || is.contains(v)) && !not.contains(v)
            }
            Cond::All(c) => c.iter().all(|c| c.holds(values)),
            Cond::Any(c) => c.iter().any(|c| c.holds(values)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Column(Vec<Node>),
    Row(Vec<Node>),
    /// A column of a panel that scrolls on its own while what stands above it stays.
    Scroll(Vec<Node>),
    Section {
        title: Option<String>,
        /// Whether it starts closed, None for one that does not fold.
        collapsed: Option<bool>,
        children: Vec<Node>,
    },
    Label {
        text: String,
        tone: Tone,
    },
    Help {
        text: String,
        tone: Tone,
    },
    /// `positive`: only a value above zero means anything, a depth or a scale.
    Number {
        field: String,
        kind: NumKind,
        min: Option<f64>,
        max: Option<f64>,
        step: Option<f64>,
        bindable: bool,
        positive: bool,
    },
    Slider {
        field: String,
        kind: NumKind,
        min: Option<f64>,
        max: Option<f64>,
        step: Option<f64>,
        bindable: bool,
        positive: bool,
    },
    Choice {
        field: String,
        options: Vec<(Value, String)>,
        style: ChoiceStyle,
        /// Whether its label shows above it. Hidden, it still names the control to a screen reader.
        caption: bool,
    },
    Toggle {
        field: String,
    },
    /// `search`: said as it is typed, drawn as a search field.
    Text {
        field: String,
        secret: bool,
        search: bool,
    },
    /// `empty`: what an empty pick means, "the whole body". `hint`: what to pick, said while it is empty.
    Target {
        field: String,
        pick: String,
        min: Option<f64>,
        max: Option<f64>,
        empty: Option<String>,
        hint: Option<String>,
    },
    /// `filter_name`: the name the file dialog gives the filter.
    File {
        field: String,
        filter: Vec<String>,
        filter_name: Option<String>,
    },
    /// `drag`: it can be dragged onto the view, a `drop` event telling where it landed. `drag_label` is the text
    /// that follows the pointer, data shown as given, the label's text without one. `place`: a press puts it on the
    /// picked face, or else on the next click in the view, telling the same `drop`.
    Button {
        style: ButtonStyle,
        drag: bool,
        place: bool,
        drag_label: Option<String>,
    },
    /// The still of what one of the plugin's own generators makes. A drag from the same surface carries it.
    Shape {
        ask: super::shapes::Ask,
        drag: bool,
        drag_label: Option<String>,
    },
    /// `drag`: its items can be dragged onto the view, as a button's. `remove`: each row has an X sending `remove`
    /// with the item's id.
    List {
        items: Vec<Item>,
        selected: Option<String>,
        reorder: bool,
        grid: bool,
        drag: bool,
        remove: bool,
    },
    Image {
        asset: String,
    },
    Progress {
        value: f64,
    },
    Summary {
        rows: Vec<SummaryRow>,
    },
    /// A feature form's rows repeated for each item of the list in `field`, named by the item's `key` value: the
    /// child `x` of the item whose key is `n3` is the field `<field>.n3.x`. Its children are number or slider rows.
    Repeat {
        field: String,
        key: String,
        children: Vec<Node>,
    },
    /// The page of a surface sheet.open shows, alone at the root of its tree.
    Sheet(super::sheet::Sheet),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub kind: Kind,
    pub visible: bool,
    pub enabled: bool,
    /// The accessible label's key, also the caption of a field.
    pub label: Option<String>,
    pub default: Option<Value>,
    /// The value the logic holds for a choice, a toggle or a text, which wins over the host's copy so the logic can
    /// move it.
    pub value: Option<Value>,
    pub visible_when: Option<Cond>,
    pub label_when: Vec<(Cond, String)>,
    /// A repeated row's label places besides the item's key, as data.
    pub label_args: Vec<(String, String)>,
}

impl Node {
    pub fn field(&self) -> Option<&str> {
        match &self.kind {
            Kind::Number { field, .. }
            | Kind::Slider { field, .. }
            | Kind::Choice { field, .. }
            | Kind::Toggle { field }
            | Kind::Text { field, .. }
            | Kind::Target { field, .. }
            | Kind::File { field, .. } => Some(field),
            _ => None,
        }
    }

    pub fn children(&self) -> &[Node] {
        match &self.kind {
            Kind::Column(c) | Kind::Row(c) | Kind::Scroll(c) | Kind::Section { children: c, .. } => c,
            _ => &[],
        }
    }

    /// Every repeat in the tree, which `children` leaves out since its rows are not fields of their own.
    pub fn repeats<'a>(&'a self, out: &mut Vec<&'a Node>) {
        if matches!(self.kind, Kind::Repeat { .. }) {
            out.push(self);
        }
        for c in self.children() {
            c.repeats(out);
        }
    }

    /// The shape the surface shows, which a drag from it carries.
    pub fn shape(&self) -> Option<&super::shapes::Ask> {
        match &self.kind {
            Kind::Shape { ask, .. } => Some(ask),
            _ => self.children().iter().filter(|c| c.visible).find_map(Node::shape),
        }
    }

    pub fn shown(&self, values: &Map<String, Value>) -> bool {
        self.visible && self.visible_when.as_ref().is_none_or(|c| c.holds(values))
    }

    /// The label key that applies with these values.
    pub fn label_now(&self, values: &Map<String, Value>) -> Option<&str> {
        self.label_when.iter().find(|(c, _)| c.holds(values)).map(|(_, l)| l.as_str()).or(self.label.as_deref())
    }

    /// The defaults of every field in the tree, the values a surface starts with.
    pub fn defaults(&self, into: &mut Map<String, Value>) {
        if let (Some(f), Some(d)) = (self.field(), &self.default) {
            into.entry(f.to_owned()).or_insert_with(|| d.clone());
        }
        for c in self.children() {
            c.defaults(into);
        }
    }

    pub fn held(&self, into: &mut Map<String, Value>) {
        let (Kind::Choice { field, .. } | Kind::Toggle { field } | Kind::Text { field, .. }) = &self.kind else {
            return self.children().iter().for_each(|c| c.held(into));
        };
        if let Some(v) = &self.value {
            into.insert(field.clone(), v.clone());
        }
        for c in self.children() {
            c.held(into);
        }
    }
}

pub const MAX_DRAG_LABEL: usize = 256;

const COMMON: &[&str] = &["type", "id", "visible", "enabled", "label", "visibleWhen", "labelWhen"];

fn own_keys(ty: &str) -> Option<&'static [&'static str]> {
    Some(match ty {
        "column" => &["children", "scroll"],
        "row" => &["children"],
        "section" => &["children", "title", "collapsed"],
        "label" | "help" => &["text", "tone"],
        "number" | "slider" => &["field", "kind", "min", "max", "step", "bindable", "positive", "default"],
        "choice" => &["field", "options", "style", "default", "value", "caption"],
        "toggle" => &["field", "default", "value"],
        "text" => &["field", "secret", "search", "default", "value"],
        "target" => &["field", "pick", "min", "max", "empty", "hint"],
        "file" => &["field", "filter", "filterName"],
        "button" => &["style", "drag", "place", "dragLabel"],
        "shape" => &["generator", "params", "threads", "drag", "dragLabel"],
        "list" | "grid" => &["items", "selected", "reorder", "drag", "remove"],
        "image" => &["asset"],
        "progress" => &["value"],
        "summary" => &["rows"],
        "repeat" => &["field", "key", "children", "default"],
        "sheet" => &["width", "height", "marks", "track"],
        _ => return None,
    })
}

/// Types whose node must carry an accessible label.
const LABELLED: &[&str] = &["number", "slider", "choice", "toggle", "text", "target", "file", "button", "shape"];

pub const MAX_THREADS: usize = 8;

fn drag_label(o: &Map<String, Value>, at: &str) -> Result<Option<String>, String> {
    match str_of(o, "dragLabel", at)? {
        Some(l) if l.len() > MAX_DRAG_LABEL => Err(format!("{at}.dragLabel is longer than {MAX_DRAG_LABEL} bytes")),
        l => Ok(l),
    }
}

/// The `threads` of a shape, in millimeters along its own Z.
fn threads(o: &Map<String, Value>, at: &str) -> Result<Vec<super::shapes::Thread>, String> {
    let list = match o.get("threads") {
        None => return Ok(vec![]),
        Some(Value::Array(a)) if a.len() <= MAX_THREADS => a,
        Some(_) => return Err(format!("{at}.threads is not a list of at most {MAX_THREADS}")),
    };
    let read = |(i, t): (usize, &Value)| {
        let at = format!("{at}.threads[{i}]");
        let t = t.as_object().ok_or_else(|| format!("{at} is not an object"))?;
        if let Some(k) = t.keys().find(|k| !matches!(k.as_str(), "diameter" | "pitch" | "from" | "to" | "left")) {
            return Err(format!("{at} has an unknown key `{k}`"));
        }
        let num = |k: &str| num_of(t, k, &at)?.map(|n| n as f32).ok_or_else(|| format!("{at} needs `{k}`"));
        let (diameter, pitch) = (num("diameter")?, num("pitch")?);
        if diameter <= 0.0 || pitch <= 0.0 {
            return Err(format!("{at}: diameter and pitch are above zero"));
        }
        let left = bool_of(t, "left", false, &at)?;
        Ok(super::shapes::Thread { diameter, pitch, from: num("from")?, to: num("to")?, left })
    };
    list.iter().enumerate().map(read).collect()
}

struct Reader {
    nodes: usize,
    ids: BTreeSet<String>,
    /// Inside a repeat, whose number rows may carry `labelArgs` as texts always may.
    repeat: bool,
}

pub const MAX_LABEL_ARGS: usize = 8;

/// The `labelArgs` of a node, a list item or a view label.
pub(super) fn label_args(o: &Map<String, Value>, at: &str) -> Result<Vec<(String, String)>, String> {
    match o.get("labelArgs") {
        None => Ok(vec![]),
        Some(Value::Object(m)) if m.len() <= MAX_LABEL_ARGS => m
            .iter()
            .map(|(k, v)| {
                let v = v.as_str().ok_or_else(|| format!("{at}.labelArgs.{k} is not a string"))?;
                Ok((text_ok(k, at)?, text_ok(v, at)?))
            })
            .collect(),
        Some(_) => Err(format!("{at}.labelArgs is not an object of at most {MAX_LABEL_ARGS} texts")),
    }
}

/// A name that sits between the dots of a field path.
pub fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn text_ok(s: &str, what: &str) -> Result<String, String> {
    if s.len() > MAX_TEXT {
        return Err(format!("{what} is longer than {MAX_TEXT} bytes"));
    }
    Ok(s.to_owned())
}

fn str_of(o: &Map<String, Value>, key: &str, at: &str) -> Result<Option<String>, String> {
    match o.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => text_ok(s, &format!("{at}.{key}")).map(Some),
        Some(_) => Err(format!("{at}.{key} is not a string")),
    }
}

fn need_str(o: &Map<String, Value>, key: &str, at: &str) -> Result<String, String> {
    str_of(o, key, at)?.ok_or_else(|| format!("{at} needs `{key}`"))
}

fn bool_of(o: &Map<String, Value>, key: &str, fallback: bool, at: &str) -> Result<bool, String> {
    match o.get(key) {
        None => Ok(fallback),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("{at}.{key} is not true or false")),
    }
}

fn num_of(o: &Map<String, Value>, key: &str, at: &str) -> Result<Option<f64>, String> {
    match o.get(key) {
        None => Ok(None),
        Some(v) => v.as_f64().filter(|n| n.is_finite()).map(Some).ok_or_else(|| format!("{at}.{key} is not a number")),
    }
}

fn one_of<T: Copy>(o: &Map<String, Value>, key: &str, at: &str, table: &[(&str, T)]) -> Result<T, String> {
    let Some(s) = str_of(o, key, at)? else { return Ok(table[0].1) };
    table.iter().find(|(k, _)| *k == s).map(|(_, v)| *v).ok_or_else(|| format!("{at}.{key} `{s}` is not known"))
}

fn cond(v: &Value, at: &str) -> Result<Cond, String> {
    let mut parts = 0;
    cond_in(v, at, 1, &mut parts)
}

fn cond_in(v: &Value, at: &str, depth: usize, parts: &mut usize) -> Result<Cond, String> {
    *parts += 1;
    if *parts > MAX_COND_PARTS {
        return Err(format!("{at}: a condition has more than {MAX_COND_PARTS} parts"));
    }
    if depth > MAX_COND_DEPTH {
        return Err(format!("{at}: conditions nest deeper than {MAX_COND_DEPTH}"));
    }
    let o = v.as_object().ok_or_else(|| format!("{at} is not an object"))?;
    for (key, all) in [("all", true), ("any", false)] {
        let Some(list) = o.get(key) else { continue };
        if o.len() != 1 {
            return Err(format!("{at}: `{key}` stands alone"));
        }
        let list = list.as_array().filter(|l| !l.is_empty()).ok_or_else(|| format!("{at}.{key} is not a list"))?;
        let c = list
            .iter()
            .enumerate()
            .map(|(i, c)| cond_in(c, &format!("{at}.{key}[{i}]"), depth + 1, parts))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(if all { Cond::All(c) } else { Cond::Any(c) });
    }
    if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "field" | "is" | "not")) {
        return Err(format!("{at} has an unknown key `{k}`"));
    }
    let list = |key: &str| -> Result<Vec<Value>, String> {
        match o.get(key) {
            None => Ok(vec![]),
            Some(Value::Array(a)) => Ok(a.clone()),
            Some(v) => Ok(vec![v.clone()]),
        }
    };
    Ok(Cond::Field { field: need_str(o, "field", at)?, is: list("is")?, not: list("not")? })
}

impl Reader {
    fn node(&mut self, v: &Value, depth: usize, at: &str) -> Result<Node, String> {
        if depth > MAX_DEPTH {
            return Err(format!("the tree is deeper than {MAX_DEPTH} levels"));
        }
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err(format!("the tree has more than {MAX_NODES} nodes"));
        }
        let o = v.as_object().ok_or_else(|| format!("{at} is not an object"))?;
        let ty = need_str(o, "type", at)?;
        let own = own_keys(&ty).ok_or_else(|| format!("{at} has an unknown type `{ty}`"))?;
        let args =
            (self.repeat && matches!(ty.as_str(), "number" | "slider")) || matches!(ty.as_str(), "label" | "help");
        if let Some(k) = o
            .keys()
            .find(|k| !COMMON.contains(&k.as_str()) && !own.contains(&k.as_str()) && !(args && *k == "labelArgs"))
        {
            return Err(format!("{at} ({ty}) has an unknown key `{k}`"));
        }
        let id = need_str(o, "id", at)?;
        let at = format!("{at} `{id}`");
        if !self.ids.insert(id.clone()) {
            return Err(format!("{at}: the id is used twice"));
        }
        let label = str_of(o, "label", &at)?;
        if LABELLED.contains(&ty.as_str()) && label.is_none() {
            return Err(format!("{at} ({ty}) needs an accessible `label`"));
        }
        let children = |r: &mut Reader| -> Result<Vec<Node>, String> {
            match o.get("children") {
                None => Ok(vec![]),
                Some(Value::Array(a)) => a.iter().map(|c| r.node(c, depth + 1, &at)).collect(),
                Some(_) => Err(format!("{at}.children is not a list")),
            }
        };
        let tone = || {
            one_of(
                o,
                "tone",
                &at,
                &[("normal", Tone::Normal), ("dim", Tone::Dim), ("warn", Tone::Warn), ("error", Tone::Error)],
            )
        };
        let num_kind = || {
            one_of(o, "kind", &at, &[("length", NumKind::Length), ("angle", NumKind::Angle), ("count", NumKind::Count)])
        };
        let field = || need_str(o, "field", &at);
        let kind = match ty.as_str() {
            "column" if bool_of(o, "scroll", false, &at)? => Kind::Scroll(children(self)?),
            "column" => Kind::Column(children(self)?),
            "row" => Kind::Row(children(self)?),
            "section" => Kind::Section {
                title: str_of(o, "title", &at)?,
                collapsed: o.contains_key("collapsed").then(|| bool_of(o, "collapsed", false, &at)).transpose()?,
                children: children(self)?,
            },
            "label" => Kind::Label { text: need_str(o, "text", &at)?, tone: tone()? },
            "help" => Kind::Help { text: need_str(o, "text", &at)?, tone: tone()? },
            "number" | "slider" => {
                let (min, max) = (num_of(o, "min", &at)?, num_of(o, "max", &at)?);
                if let (Some(a), Some(b)) = (min, max) {
                    if a > b {
                        return Err(format!("{at}: min is above max"));
                    }
                }
                let step = num_of(o, "step", &at)?;
                if step.is_some_and(|s| s <= 0.0) {
                    return Err(format!("{at}: step is not positive"));
                }
                let (field, kind, bindable) = (field()?, num_kind()?, bool_of(o, "bindable", false, &at)?);
                let positive = bool_of(o, "positive", false, &at)?;
                if ty == "number" {
                    Kind::Number { field, kind, min, max, step, bindable, positive }
                } else {
                    if min.is_none() || max.is_none() {
                        return Err(format!("{at}: a slider needs min and max"));
                    }
                    Kind::Slider { field, kind, min, max, step, bindable, positive }
                }
            }
            "choice" => {
                let raw = o.get("options").and_then(Value::as_array).ok_or_else(|| format!("{at} needs `options`"))?;
                let mut options = Vec::new();
                for (i, opt) in raw.iter().enumerate() {
                    let oo = opt.as_object().ok_or_else(|| format!("{at}.options[{i}] is not an object"))?;
                    let value = oo.get("value").cloned().ok_or_else(|| format!("{at}.options[{i}] needs `value`"))?;
                    if options.iter().any(|(v, _)| *v == value) {
                        return Err(format!("{at}.options[{i}] repeats the value {value}"));
                    }
                    self.nodes += 1;
                    if self.nodes > MAX_NODES {
                        return Err(format!("the tree has more than {MAX_NODES} nodes"));
                    }
                    options.push((value, need_str(oo, "label", &format!("{at}.options[{i}]"))?));
                }
                if options.is_empty() {
                    return Err(format!("{at} has no options"));
                }
                let style = one_of(
                    o,
                    "style",
                    &at,
                    &[
                        ("dropdown", ChoiceStyle::Dropdown),
                        ("segmented", ChoiceStyle::Segmented),
                        ("chips", ChoiceStyle::Chips),
                    ],
                )?;
                Kind::Choice { field: field()?, options, style, caption: bool_of(o, "caption", true, &at)? }
            }
            "toggle" => Kind::Toggle { field: field()? },
            "text" => Kind::Text {
                field: field()?,
                secret: bool_of(o, "secret", false, &at)?,
                search: bool_of(o, "search", false, &at)?,
            },
            "target" => {
                let pick = str_of(o, "pick", &at)?.unwrap_or_else(|| "faces".into());
                if !matches!(pick.as_str(), "faces" | "edges" | "bodies") {
                    return Err(format!("{at}.pick `{pick}` is not known"));
                }
                Kind::Target {
                    field: field()?,
                    pick,
                    min: num_of(o, "min", &at)?,
                    max: num_of(o, "max", &at)?,
                    empty: str_of(o, "empty", &at)?,
                    hint: str_of(o, "hint", &at)?,
                }
            }
            "file" => {
                let filter = match o.get("filter") {
                    None => vec![],
                    Some(Value::Array(a)) => a
                        .iter()
                        .map(|e| e.as_str().map(str::to_owned).ok_or_else(|| format!("{at}.filter holds a non string")))
                        .collect::<Result<_, _>>()?,
                    Some(_) => return Err(format!("{at}.filter is not a list")),
                };
                Kind::File { field: field()?, filter, filter_name: str_of(o, "filterName", &at)? }
            }
            "button" => Kind::Button {
                style: one_of(
                    o,
                    "style",
                    &at,
                    &[
                        ("secondary", ButtonStyle::Secondary),
                        ("primary", ButtonStyle::Primary),
                        ("danger", ButtonStyle::Danger),
                    ],
                )?,
                drag: bool_of(o, "drag", false, &at)?,
                place: bool_of(o, "place", false, &at)?,
                drag_label: drag_label(o, &at)?,
            },
            "shape" => Kind::Shape {
                ask: super::shapes::Ask {
                    generator: need_str(o, "generator", &at)?,
                    params: o.get("params").cloned().unwrap_or_else(|| Value::Object(Map::new())),
                    threads: threads(o, &at)?,
                },
                drag: bool_of(o, "drag", false, &at)?,
                drag_label: drag_label(o, &at)?,
            },
            "list" | "grid" => {
                let raw = match o.get("items") {
                    None => &vec![],
                    Some(Value::Array(a)) => a,
                    Some(_) => return Err(format!("{at}.items is not a list")),
                };
                let mut items = Vec::new();
                for (i, it) in raw.iter().enumerate() {
                    let at = format!("{at}.items[{i}]");
                    let io = it.as_object().ok_or_else(|| format!("{at} is not an object"))?;
                    self.nodes += 1;
                    if self.nodes > MAX_NODES {
                        return Err(format!("the tree has more than {MAX_NODES} nodes"));
                    }
                    let id = need_str(io, "id", &at)?;
                    if items.iter().any(|it: &Item| it.id == id) {
                        return Err(format!("{at} repeats the id `{id}`"));
                    }
                    items.push(Item {
                        id,
                        label: need_str(io, "label", &at)?,
                        detail: str_of(io, "detail", &at)?,
                        icon: str_of(io, "icon", &at)?,
                        label_args: label_args(io, &at)?,
                    });
                }
                Kind::List {
                    items,
                    selected: str_of(o, "selected", &at)?,
                    reorder: bool_of(o, "reorder", false, &at)?,
                    grid: ty == "grid",
                    drag: bool_of(o, "drag", false, &at)?,
                    remove: bool_of(o, "remove", false, &at)?,
                }
            }
            "image" => Kind::Image { asset: need_str(o, "asset", &at)? },
            "sheet" if depth > 0 => return Err(format!("{at}: a sheet stands alone at the root")),
            "sheet" => Kind::Sheet(super::sheet::parse(o, &at)?),
            "progress" => {
                let value = num_of(o, "value", &at)?.unwrap_or(0.0);
                Kind::Progress { value: value.clamp(0.0, 1.0) }
            }
            "summary" => {
                let raw = match o.get("rows") {
                    None => &vec![],
                    Some(Value::Array(a)) => a,
                    Some(_) => return Err(format!("{at}.rows is not a list")),
                };
                let mut rows = Vec::new();
                for (i, row) in raw.iter().enumerate() {
                    let at = format!("{at}.rows[{i}]");
                    let ro = row.as_object().ok_or_else(|| format!("{at} is not an object"))?;
                    if let Some(k) = ro.keys().find(|k| !matches!(k.as_str(), "label" | "value")) {
                        return Err(format!("{at} has an unknown key `{k}`"));
                    }
                    self.nodes += 1;
                    if self.nodes > MAX_NODES {
                        return Err(format!("the tree has more than {MAX_NODES} nodes"));
                    }
                    rows.push(SummaryRow { label: need_str(ro, "label", &at)?, value: need_str(ro, "value", &at)? });
                }
                Kind::Summary { rows }
            }
            "repeat" => {
                if self.repeat {
                    return Err(format!("{at}: a repeat cannot hold another"));
                }
                let (field, key) = (field()?, need_str(o, "key", &at)?);
                if !plain(&field) || !plain(&key) {
                    return Err(format!("{at}: field and key are plain names"));
                }
                self.repeat = true;
                let rows = children(self);
                self.repeat = false;
                let rows = rows?;
                for r in &rows {
                    match &r.kind {
                        Kind::Number { field, .. } | Kind::Slider { field, .. } if plain(field) => {}
                        _ => return Err(format!("{at}: `{}` is not a number or slider with a plain field", r.id)),
                    }
                }
                Kind::Repeat { field, key, children: rows }
            }
            _ => unreachable!("own_keys knows every type"),
        };
        let label_when = match o.get("labelWhen") {
            None => vec![],
            Some(Value::Array(a)) => a
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    let at = format!("{at}.labelWhen[{i}]");
                    let eo = e.as_object().ok_or_else(|| format!("{at} is not an object"))?;
                    let when = eo.get("when").ok_or_else(|| format!("{at} needs `when`"))?;
                    Ok((cond(when, &at)?, need_str(eo, "label", &at)?))
                })
                .collect::<Result<_, String>>()?,
            Some(_) => return Err(format!("{at}.labelWhen is not a list")),
        };
        Ok(Node {
            id,
            kind,
            visible: bool_of(o, "visible", true, &at)?,
            enabled: bool_of(o, "enabled", true, &at)?,
            label,
            default: o.get("default").cloned(),
            value: o.get("value").cloned(),
            visible_when: o.get("visibleWhen").map(|c| cond(c, &format!("{at}.visibleWhen"))).transpose()?,
            label_when,
            label_args: label_args(o, &at)?,
        })
    }
}

/// Reads and checks a tree. Anything the host does not know is refused whole, so nothing half drawn reaches the
/// person.
pub fn parse(json: &str) -> Result<Node, String> {
    if json.len() > MAX_TREE_BYTES {
        return Err("the tree is larger than 1 MB".into());
    }
    let v: Value = serde_json::from_str(json).map_err(|e| format!("the tree is not JSON: {e}"))?;
    Reader { nodes: 0, ids: BTreeSet::new(), repeat: false }.node(&v, 0, "root")
}

/// A package's UI strings: its locale, then English, then the key itself, so a plugin can show data it holds
/// (a printer's name, a count) without a key for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strings {
    lang: BTreeMap<String, String>,
    en: BTreeMap<String, String>,
}

impl Strings {
    pub fn read(dir: &std::path::Path, lang: &str) -> Strings {
        let load = |l: &str| -> BTreeMap<String, String> {
            std::fs::read(dir.join("locales").join(format!("{l}.json")))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .map(|v| flatten(&v))
                .unwrap_or_default()
        };
        Strings { lang: if lang == "en" { BTreeMap::new() } else { load(lang) }, en: load("en") }
    }

    #[cfg(test)]
    pub fn from_maps(lang: BTreeMap<String, String>, en: BTreeMap<String, String>) -> Strings {
        Strings { lang, en }
    }

    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.lang.get(key).or_else(|| self.en.get(key)).map(String::as_str).unwrap_or(key)
    }

    /// The text of `key` with each `{name}` replaced by its value, in one pass so a value is never read as a place.
    pub fn fill(&self, key: &str, args: &[(String, String)]) -> String {
        let mut out = String::new();
        let mut rest = self.t(key);
        while let Some(open) = rest.find('{') {
            out.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            let hit = after.find('}').and_then(|close| Some((args.iter().find(|(k, _)| *k == after[..close])?, close)));
            match hit {
                Some(((_, v), close)) => {
                    out.push_str(v);
                    rest = &after[close + 1..];
                }
                None => {
                    out.push('{');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out
    }
}

/// `{"a": {"b": "x"}}` as `a.b = x`, the shape of the app's own locale files.
pub fn flatten(v: &Value) -> BTreeMap<String, String> {
    fn walk(v: &Value, prefix: &str, out: &mut BTreeMap<String, String>) {
        match v {
            Value::Object(o) => {
                for (k, c) in o {
                    let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                    walk(c, &key, out);
                }
            }
            Value::String(s) => {
                out.insert(prefix.to_owned(), s.clone());
            }
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    walk(v, "", &mut out);
    out
}
