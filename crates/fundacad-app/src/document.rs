//! What the shell shows of a document: its history and its parameters. `Document::from_funda` reads it from the
//! session's .funda document, `Document::sample` is the bracket of the Vue workspace capture, which the tests use.

use gpui::SharedString;
use serde_json::{Map, Value};

/// Stays Ok for every step read from a file until the viewport exposes the build's `featureErrors`.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Health {
    #[default]
    Ok,
    Warning,
    Error,
}

/// Where an edited value goes in the .funda document.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A number in a feature, `features[id].key`.
    Field { feature: String, key: String },
    /// A named parameter, set through the table so everything bound to it follows.
    Def(String),
}

impl Target {
    pub fn key(&self) -> String {
        match self {
            Target::Field { feature, key } => format!("f:{feature}:{key}"),
            Target::Def(name) => format!("p:{name}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Param {
    pub label: SharedString,
    pub value: f64,
    pub unit: &'static str,
    /// Set when the value is bound to an expression, shown in place of the number.
    pub expr: Option<SharedString>,
    /// Where an edit goes, None while the value is bound to an expression.
    pub target: Option<Target>,
}

#[derive(Clone, Debug)]
pub struct Feature {
    pub id: String,
    /// The icon of the feature type.
    pub glyph: &'static str,
    pub name: SharedString,
    pub health: Health,
    pub suppressed: bool,
    pub params: Vec<Param>,
}

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub name: SharedString,
    pub dirty: bool,
    pub features: Vec<Feature>,
    /// Features at and past this index are rolled back.
    pub marker: usize,
    /// The document's named parameters, the ones no feature field owns.
    #[allow(dead_code)]
    pub named: Vec<Param>,
}

impl Document {
    /// An opened file until the engine link reads its history: its name and nothing else.
    pub fn named(name: SharedString) -> Self {
        Self { name, ..Default::default() }
    }

    pub fn can_step_back(&self) -> bool {
        self.marker > 0
    }

    pub fn can_step_forward(&self) -> bool {
        self.marker < self.features.len()
    }

    pub fn set_marker(&mut self, at: usize) {
        self.marker = at.min(self.features.len());
    }

    #[cfg(test)]
    pub fn sample() -> Self {
        let mm = |label: &str, value: f64| Param {
            label: label.to_string().into(),
            value,
            unit: "mm",
            expr: None,
            target: None,
        };
        let sketch = |id: &str, params| Feature {
            id: id.into(),
            glyph: "sketch",
            name: "Sketch".into(),
            health: Health::Ok,
            suppressed: false,
            params,
        };
        let extrude = |id: &str, params| Feature {
            id: id.into(),
            glyph: "extrude",
            name: "Extrude".into(),
            health: Health::Ok,
            suppressed: false,
            params,
        };
        Self {
            name: "Untitled".into(),
            dirty: true,
            features: vec![
                sketch("s1", vec![]),
                extrude("e1", vec![mm("Distance", 10.)]),
                sketch("s2", vec![]),
                extrude(
                    "e2",
                    vec![Param {
                        label: "Distance".into(),
                        value: 40.,
                        unit: "mm",
                        expr: Some("height".into()),
                        target: None,
                    }],
                ),
            ],
            marker: 4,
            named: vec![],
        }
    }
}

fn unit_of(def_unit: &str) -> &'static str {
    match def_unit {
        "mm" => "mm",
        "deg" => "°",
        _ => "",
    }
}

/// The icon and the English name of a feature type.
pub(crate) fn meta(f: &Map<String, Value>) -> (&'static str, String) {
    let ty = f.get("type").and_then(Value::as_str).unwrap_or("");
    if let Some((glyph, label)) = built_in(f) {
        return (glyph, label.to_string());
    }
    match crate::plugins::features::kind(ty) {
        Some(k) => (k.glyph, crate::i18n::t(k.name)),
        None => ("dot", ty.to_string()),
    }
}

/// The glyph and name of a step the app itself makes, None for a plugin's or an unknown type.
pub(crate) fn built_in(f: &Map<String, Value>) -> Option<(&'static str, &'static str)> {
    let ty = f.get("type").and_then(Value::as_str).unwrap_or("");
    Some(match ty {
        "sketch" => ("sketch", "Sketch"),
        "extrude" if f.get("thin") == Some(&Value::Bool(true)) => ("extrude", "Thin extrude"),
        "extrude" => ("extrude", "Extrude"),
        "fillet" => ("fillet", "Fillet"),
        "chamfer" => ("chamfer", "Chamfer"),
        "press-pull" => ("presspull", "Press/Pull"),
        "deleteFace" => ("deleteFace", "Delete Face"),
        "mirror" => ("mirror", "Mirror"),
        "revolve" => ("revolve", "Revolve"),
        "loft" => ("loft", "Loft"),
        "sweep" => ("sweep", "Sweep"),
        "pipe" => ("pipe", "Pipe"),
        "rib" if f.get("kind").and_then(Value::as_str) == Some("web") => ("web", "Web"),
        "rib" => ("rib", "Rib"),
        "datumPlane" => ("datumPlane", "Datum Plane"),
        "datumPoint" => ("datumPoint", "Datum Point"),
        "datumAxis" => ("datumAxis", "Datum Axis"),
        "curve" => match f.get("kind").and_then(Value::as_str) {
            Some("cross") => ("curveCross", "Intersection Curve"),
            Some("bridge") => ("curveBridge", "Bridge Curve"),
            _ => ("curve", "3D Curve"),
        },
        "import" => ("import", "Import"),
        "split" => ("split", "Split Body"),
        "separate" => ("split", "Separate"),
        "imprint" => ("imprint", "Divide Face"),
        "boolean" => match f.get("operation").and_then(Value::as_str) {
            Some("union") => ("booleanUnion", "Union"),
            Some("subtract") => ("booleanSubtract", "Subtract"),
            Some("intersect") => ("booleanIntersect", "Intersect"),
            _ => ("booleanUnion", "Boolean"),
        },
        "box" => ("box", "Box"),
        "cylinder" => ("cylinder", "Cylinder"),
        "cone" => ("cone", "Cone"),
        "sphere" => ("sphere", "Sphere"),
        "torus" => ("torus", "Torus"),
        "shell" => ("shell", "Shell"),
        "offsetFace" => ("offsetFace", "Offset Face"),
        "fillSurface" => ("fillSurface", "Surface Patch"),
        "thicken" => ("thicken", "Thicken"),
        "draft" => ("draft", "Draft"),
        "hole" => ("hole", "Hole"),
        "thread" => ("thread", "Thread"),
        "textOnFace" => ("text", "Text on Face"),
        "emboss" => ("emboss", "Emboss"),
        "patternRect" => ("patternRect", "Rect Pattern"),
        "patternLinear" => ("patternLinear", "Linear Pattern"),
        "patternCircular" => ("patternCircular", "Circular Pattern"),
        "patternPath" => ("patternPath", "Path Pattern"),
        "simplifyMesh" => ("simplifyMesh", "Simplify Mesh"),
        "cleanUp" => ("cleanUp", "Clean Up"),
        "scale" => ("scale", "Scale"),
        "move" => ("move", "Move"),
        "duplicate" => ("copy", "Duplicate"),
        "joint" => ("assembly", "Joint"),
        "mechanism" => ("mechanism", "Mechanism"),
        "freeform" => ("freeform", "Freeform"),
        "removeBody" => ("removeBody", "Remove Body"),
        _ => return None,
    })
}

fn is_plain_number(expr: &str) -> bool {
    expr.trim().parse::<f64>().is_ok_and(f64::is_finite)
}

/// The number in a field's text, a trailing unit allowed, None when it is not one.
pub fn parse_value(text: &str) -> Option<f64> {
    let t = text.trim();
    let t = ["mm", "deg", "°"].iter().find_map(|u| t.strip_suffix(u)).unwrap_or(t);
    t.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

pub(crate) fn number(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 9_007_199_254_740_992.0 {
        Value::from(v as i64)
    } else {
        Value::from(v)
    }
}

/// Writes an edited value into the document: a named parameter through the table, a feature field in place.
pub fn apply(doc: &mut Map<String, Value>, target: &Target, value: f64) -> Result<(), String> {
    if !value.is_finite() {
        return Err(format!("{value} is not a finite number"));
    }
    match target {
        Target::Def(name) => fundacad_client::set_param(doc, name, value),
        Target::Field { feature, key } => {
            let field = doc
                .get_mut("features")
                .and_then(Value::as_array_mut)
                .and_then(|fs| fs.iter_mut().find(|f| f.get("id").and_then(Value::as_str) == Some(feature)))
                .and_then(Value::as_object_mut)
                .and_then(|f| f.get_mut(key))
                .ok_or_else(|| format!("the document has no {key} on {feature}"))?;
            *field = number(value);
            Ok(())
        }
    }
}

impl Document {
    /// The shell's view of a .funda document.
    pub fn from_funda(name: SharedString, doc: &Map<String, Value>) -> Self {
        let defs = doc.get("paramDefs").and_then(Value::as_object);
        let sketch_params = crate::sketch::solve::params(doc);
        let features: Vec<&Map<String, Value>> =
            doc.get("features").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
        let suppressed: Vec<&str> =
            doc.get("suppressed").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let bound = |id: &str, key: &str| {
            defs?.iter().find(|(_, d)| {
                let t = d.get("target");
                t.and_then(|t| t.get("kind")).and_then(Value::as_str) == Some("feature")
                    && t.and_then(|t| t.get("feature")).and_then(Value::as_str) == Some(id)
                    && t.and_then(|t| t.get("field")).and_then(Value::as_str) == Some(key)
            })
        };
        let table_value = |n: &str| doc.get("parameters").and_then(|p| p.get(n)).and_then(Value::as_f64).unwrap_or(0.);

        let mut steps = Vec::new();
        for f in &features {
            let id = f.get("id").and_then(Value::as_str).unwrap_or("");
            let (glyph, label) = meta(f);
            let own = f.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
            let mut params = Vec::new();
            for n in
                crate::inspector::num_fields(f.get("type").and_then(Value::as_str).unwrap_or(""), f, &sketch_params)
            {
                let (key, label, kind) = (n.key.as_str(), n.label.as_str(), n.kind);
                let Some(raw) = f.get(key) else { continue };
                let ty = f.get("type").and_then(Value::as_str).unwrap_or("");
                let param = |value, expr: Option<&str>, target| Param {
                    label: label.to_string().into(),
                    value: crate::inspector::fields::shown_value(ty, key, value),
                    unit: kind.unit(),
                    expr: expr.map(|e| e.to_string().into()),
                    target,
                };
                let own_target = || Target::Field { feature: id.to_string(), key: key.to_string() };
                params.push(match (bound(id, key), raw) {
                    (Some((n, d)), _) => {
                        let expr = d.get("expr").and_then(Value::as_str).unwrap_or("");
                        let value = d.get("value").and_then(Value::as_f64).unwrap_or(0.);
                        if is_plain_number(expr) {
                            param(value, None, Some(Target::Def(n.clone())))
                        } else {
                            param(value, Some(expr), None)
                        }
                    }
                    (None, Value::Number(n)) => param(n.as_f64().unwrap_or(0.), None, Some(own_target())),
                    (None, Value::String(name)) => param(table_value(name), Some(name), None),
                    _ => continue,
                });
            }
            steps.push(Feature {
                id: id.to_string(),
                glyph,
                name: own.map_or(label, str::to_string).into(),
                health: Health::Ok,
                suppressed: suppressed.contains(&id),
                params,
            });
        }

        let marker = doc.get("rollback").and_then(Value::as_u64).map_or(steps.len(), |m| (m as usize).min(steps.len()));

        let named = defs
            .into_iter()
            .flatten()
            .filter(|(_, d)| d.get("target").is_none() && d.get("hidden") != Some(&Value::Bool(true)))
            .map(|(n, d)| {
                let expr = d.get("expr").and_then(Value::as_str).unwrap_or("");
                let literal = is_plain_number(expr);
                Param {
                    label: n.clone().into(),
                    value: d.get("value").and_then(Value::as_f64).unwrap_or(0.),
                    unit: unit_of(d.get("unit").and_then(Value::as_str).unwrap_or("")),
                    expr: (!literal).then(|| expr.to_string().into()),
                    target: literal.then(|| Target::Def(n.clone())),
                }
            })
            .collect();

        Self { name, dirty: false, marker, features: steps, named }
    }
}

#[cfg(test)]
#[path = "document_tests.rs"]
mod tests;
