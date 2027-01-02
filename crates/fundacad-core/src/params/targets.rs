//! Writes evaluated parameters into the feature fields they drive, the twin of `src/document/numFields.ts`. The app
//! binds a field to a model parameter on first open, so the field only moves when its value is written back.
//! `write_targets` leaves sketch targets out: a sketch wants a re-solve after the write, see `write_target`.

use serde_json::{Map, Value};

use super::eval::js_round;
use super::FieldKind;

use FieldKind::{Angle, Count, Length};

/// The numeric fields of each feature type the app owns, checked on both sides against tests/vectors/params.json.
pub const FEATURE_NUM_FIELDS: &[(&str, &[(&str, FieldKind)])] = &[
    (
        "extrude",
        &[
            ("distance", Length),
            ("taper", Angle),
            ("startOffset", Length),
            ("endOffset", Length),
            ("distance2", Length),
            ("taper2", Angle),
            ("endOffset2", Length),
            ("thickness", Length),
            ("thickness2", Length),
        ],
    ),
    ("fillet", &[("radius", Length), ("profile", Count)]),
    ("chamfer", &[("distance", Length), ("distance2", Length)]),
    ("press-pull", &[("distance", Length), ("taper", Angle), ("upToOffset", Length)]),
    ("revolve", &[("angle", Angle), ("pitch", Length)]),
    (
        "datumPlane",
        &[
            ("offset", Length),
            ("tiltX", Angle),
            ("tiltY", Angle),
            ("spin", Angle),
            ("shiftX", Length),
            ("shiftY", Length),
        ],
    ),
    ("box", &[("length", Length), ("width", Length), ("height", Length)]),
    ("cylinder", &[("radius", Length), ("height", Length)]),
    ("cone", &[("bottomRadius", Length), ("topRadius", Length), ("height", Length)]),
    ("sphere", &[("radius", Length)]),
    ("torus", &[("majorRadius", Length), ("minorRadius", Length)]),
    ("shell", &[("thickness", Length)]),
    ("loft", &[("startStrength", Count), ("endStrength", Count)]),
    ("curve", &[("startStrength", Count), ("endStrength", Count)]),
    ("sweep", &[("twist", Angle), ("endScale", Count)]),
    ("pipe", &[("diameter", Length), ("thickness", Length), ("bendRadius", Length)]),
    ("rib", &[("thickness", Length), ("depth", Length)]),
    ("offsetFace", &[("distance", Length)]),
    ("thicken", &[("thickness", Length)]),
    ("draft", &[("angle", Angle)]),
    (
        "hole",
        &[
            ("diameter", Length),
            ("depth", Length),
            ("cbDiameter", Length),
            ("cbDepth", Length),
            ("csDiameter", Length),
            ("csAngle", Angle),
            ("leadIn", Length),
        ],
    ),
    ("textOnFace", &[("height", Length), ("depth", Length), ("angle", Angle)]),
    ("emboss", &[("depth", Length), ("angle", Angle), ("scale", Count)]),
    ("thread", &[("pitch", Length), ("starts", Count), ("offset", Length), ("length", Length), ("clearance", Length)]),
    ("patternRect", &[("countX", Count), ("countY", Count), ("spacingX", Length), ("spacingY", Length)]),
    ("patternLinear", &[("count", Count), ("spacing", Length)]),
    ("patternCircular", &[("count", Count), ("angle", Angle)]),
    ("patternPath", &[("count", Count), ("spacing", Length), ("startOffset", Length), ("endOffset", Length)]),
    ("simplifyMesh", &[("tolerance", Angle)]),
    ("cleanUp", &[("tolerance", Length)]),
    ("scale", &[("factor", Count), ("sx", Count), ("sy", Count), ("sz", Count)]),
    ("move", &[("dx", Length), ("dy", Length), ("dz", Length), ("rx", Angle), ("ry", Angle), ("rz", Angle)]),
    ("joint", &[("offset", Length), ("angle", Angle)]),
    ("mechanism", &[("offset", Length), ("angle", Angle)]),
    ("duplicate", &[("dx", Length), ("dy", Length), ("dz", Length), ("rx", Angle), ("ry", Angle), ("rz", Angle)]),
];

/// `COMMON_NUM_FIELDS`: rows any feature may carry, listed only on a feature
/// that has the field, so a removed condition is not written straight back.
pub const COMMON_NUM_FIELDS: &[(&str, FieldKind)] = &[("activeWhen", Count)];

/// `INT_FIELDS`: integer-only fields and their least legal value.
pub const INT_FIELDS: &[(&str, f64)] = &[
    ("sides", 3.0),
    ("count", 1.0),
    ("countX", 1.0),
    ("countY", 1.0),
    ("rings", 1.0),
    ("starts", 1.0),
    ("seed", f64::NEG_INFINITY),
];

/// `featureNumFields`: the field paths a parameter may drive. A type the app does not describe lists its own numbers,
/// as the app does for a plugin that is not loaded, always the case here.
pub fn feature_num_fields(kind: &str, values: &Map<String, Value>) -> Vec<(String, FieldKind)> {
    let mut rows: Vec<(String, FieldKind)> = match FEATURE_NUM_FIELDS.iter().find(|(k, _)| *k == kind) {
        Some((_, own)) => own.iter().map(|(f, k)| ((*f).to_owned(), *k)).collect(),
        None => raw_num_fields(values),
    };
    if kind == "curve" {
        rows.extend(point_fields(values));
    }
    for (field, k) in COMMON_NUM_FIELDS {
        if values.contains_key(*field) {
            rows.push(((*field).to_owned(), *k));
        }
    }
    if kind == "mechanism" {
        let joints = values.get("joints").and_then(Value::as_array);
        let drive = joints.and_then(|j| j.iter().find(|j| j.get("id") == values.get("drive")));
        let k = if drive.is_some_and(|j| j["mode"] == "slider") { Length } else { Angle };
        let limits = ["min", "max"].into_iter().filter(|f| values.contains_key(*f));
        rows.extend(limits.map(|f| (f.to_owned(), k)));
    }
    rows
}

/// The places of a 3D Curve's typed points, one on the model stands where that puts it.
fn point_fields(values: &Map<String, Value>) -> Vec<(String, FieldKind)> {
    let points = values.get("points").and_then(Value::as_array).into_iter().flatten();
    let typed = points.filter(|p| p.get("on").is_none_or(Value::is_null));
    typed
        .filter_map(|p| p.get("id")?.as_str())
        .flat_map(|id| ["x", "y", "z"].map(|axis| (format!("points.{id}.{axis}"), Length)))
        .collect()
}

/// `rawNumFields`: every number on the feature, and every number in a list of
/// entries that are all named, by `list.<name>.field`.
fn raw_num_fields(values: &Map<String, Value>) -> Vec<(String, FieldKind)> {
    let mut out = Vec::new();
    for (k, v) in values {
        if k == "id" || k == "type" || COMMON_NUM_FIELDS.iter().any(|(f, _)| f == k) {
            continue;
        }
        if v.is_number() {
            out.push((k.clone(), Count));
        }
        let Some(list) = v.as_array() else { continue };
        let named: Option<Vec<_>> =
            list.iter().map(|e| e.as_object().and_then(|e| Some((entry_name(e)?, e)))).collect();
        for (id, e) in named.into_iter().flatten() {
            for (ek, ev) in e {
                if ek != "id" && ev.is_number() {
                    out.push((format!("{k}.{id}.{ek}"), Count));
                }
            }
        }
    }
    out
}

/// What a field path calls an entry of a list: its `id`, or the `key` a plugin's form gave it instead.
pub fn entry_name(entry: &Map<String, Value>) -> Option<&str> {
    entry.get("id").or_else(|| entry.get("key"))?.as_str()
}

/// `fieldHolder`: the object a field path lands in and its key. A segment after a list names the entry by its
/// `entry_name`, so `nodes.n3.sx` stays the same node however the list is reordered.
pub fn field_holder<'a, 'p>(root: &'a Map<String, Value>, path: &'p str) -> Option<(&'a Map<String, Value>, &'p str)> {
    let parts: Vec<&str> = path.split('.').collect();
    let n = parts.len();
    let mut holder = root;
    let mut i = 0;
    while i + 1 < n {
        holder = match holder.get(parts[i])? {
            Value::Array(list) => {
                i += 1;
                let id = parts[i];
                list.iter().filter_map(Value::as_object).find(|e| entry_name(e) == Some(id))?
            }
            Value::Object(next) => next,
            _ => return None,
        };
        if i + 1 == n {
            return None;
        }
        i += 1;
    }
    Some((holder, parts[n - 1]))
}

pub fn field_holder_mut<'a, 'p>(
    root: &'a mut Map<String, Value>,
    path: &'p str,
) -> Option<(&'a mut Map<String, Value>, &'p str)> {
    let parts: Vec<&str> = path.split('.').collect();
    let n = parts.len();
    let mut holder = root;
    let mut i = 0;
    while i + 1 < n {
        holder = match holder.get_mut(parts[i])? {
            Value::Array(list) => {
                i += 1;
                let id = parts[i];
                list.iter_mut().filter_map(Value::as_object_mut).find(|e| entry_name(e) == Some(id))?
            }
            Value::Object(next) => next,
            _ => return None,
        };
        if i + 1 == n {
            return None;
        }
        i += 1;
    }
    Some((holder, parts[n - 1]))
}

pub fn read_field<'a>(root: &'a Map<String, Value>, path: &str) -> Option<&'a Value> {
    let (holder, key) = field_holder(root, path)?;
    holder.get(key)
}

/// `resolveTarget` for a feature target: the feature exists, its type lists `field`, and the path lands. A parameter
/// whose target stops resolving has lost its dimension, and `recompute` drops it.
pub fn feature_target_resolves(features: &[Value], feature: &str, field: &str) -> bool {
    let Some(f) =
        features.iter().find(|f| f.get("id").and_then(Value::as_str) == Some(feature)).and_then(Value::as_object)
    else {
        return false;
    };
    let kind = f.get("type").and_then(Value::as_str).unwrap_or_default();
    feature_num_fields(kind, f).iter().any(|(path, _)| path == field) && field_holder(f, field).is_some()
}

/// `coerceForField`: integer fields round (halves up, as `Math.round`) and
/// clamp to their least legal value.
pub fn coerce_for_field(field: &str, value: f64) -> f64 {
    match INT_FIELDS.iter().find(|(f, _)| *f == field) {
        Some((_, min)) => js_round(value).max(*min),
        None => value,
    }
}

/// `writeTarget` for a feature target. False when the target does not resolve, the value is not finite, or the field
/// already holds it.
pub fn write_feature_target(features: &mut [Value], feature: &str, field: &str, value: f64) -> bool {
    if !value.is_finite() || !feature_target_resolves(features, feature, field) {
        return false;
    }
    let Some(f) = features
        .iter_mut()
        .find(|f| f.get("id").and_then(Value::as_str) == Some(feature))
        .and_then(Value::as_object_mut)
    else {
        return false;
    };
    let Some((holder, key)) = field_holder_mut(f, field) else {
        return false;
    };
    let v = coerce_for_field(key, value);
    if holder.get(key).and_then(Value::as_f64) == Some(v) {
        return false;
    }
    holder.insert(key.to_owned(), number(v));
    true
}

/// A whole number is written without a fraction, as the app's JSON is.
pub(crate) fn number(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 9_007_199_254_740_992.0 {
        Value::from(v as i64)
    } else {
        Value::from(v)
    }
}

/// Writes every feature target in `paramDefs` from its parameter's cached `value`, in table order, as `recompute`
/// does after evaluating the table.
pub fn write_targets(doc: &mut Map<String, Value>) {
    let writes: Vec<(String, String, f64)> = doc
        .get("paramDefs")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(_, d)| {
            let (feature, field) = feature_target(d)?;
            Some((feature.to_owned(), field.to_owned(), d.get("value")?.as_f64()?))
        })
        .collect();
    let Some(features) = doc.get_mut("features").and_then(Value::as_array_mut) else {
        return;
    };
    for (feature, field, value) in writes {
        write_feature_target(features, &feature, &field, value);
    }
}

/// The feature and field a parameter definition targets, when its target is a
/// `{kind: "feature"}` one.
pub fn feature_target(def: &Value) -> Option<(&str, &str)> {
    let t = def.get("target")?;
    if t.get("kind").and_then(Value::as_str) != Some("feature") {
        return None;
    }
    Some((t.get("feature")?.as_str()?, t.get("field")?.as_str()?))
}

/// `RIGID_ENTITY_NUM_FIELDS`: the sketch shapes the solver keeps rigid, the only entities a parameter may own directly.
pub const RIGID_ENTITY_NUM_FIELDS: &[(&str, &[(&str, FieldKind)])] = &[
    ("polygon", &[("x", Length), ("y", Length), ("radius", Length), ("sides", Count), ("angle", Angle)]),
    ("slot", &[("x1", Length), ("y1", Length), ("x2", Length), ("y2", Length), ("width", Length)]),
    ("ellipse", &[("x", Length), ("y", Length), ("rx", Length), ("ry", Length), ("angle", Angle)]),
    (
        "text",
        &[
            ("x", Length),
            ("y", Length),
            ("height", Length),
            ("angle", Angle),
            ("positionOnPath", Count),
            ("boxWidth", Length),
        ],
    ),
];

pub const PATTERN_NUM_FIELDS: &[(&str, &[(&str, FieldKind)])] = &[
    (
        "patternRect",
        &[("countX", Count), ("countY", Count), ("spacingX", Length), ("spacingY", Length), ("angle", Angle)],
    ),
    ("patternCircular", &[("cx", Length), ("cy", Length), ("count", Count), ("angle", Angle)]),
    ("hexHoles", &[("cx", Length), ("cy", Length), ("diameter", Length), ("spacing", Length), ("rings", Count)]),
    ("honeycomb", &[("cx", Length), ("cy", Length), ("diameter", Length), ("spacing", Length), ("rings", Count)]),
    ("boltCircle", &[("cx", Length), ("cy", Length), ("bcd", Length), ("count", Count), ("diameter", Length)]),
    (
        "gridHoles",
        &[
            ("cx", Length),
            ("cy", Length),
            ("diameter", Length),
            ("countX", Count),
            ("countY", Count),
            ("spacingX", Length),
            ("spacingY", Length),
        ],
    ),
];

fn lists(table: &[(&str, &[(&str, FieldKind)])], kind: &str, field: &str) -> bool {
    table.iter().any(|(k, fields)| *k == kind && fields.iter().any(|(f, _)| *f == field))
}

/// A sketch target's place: the sketch's index in `features`, its list, the entry's index and the field.
fn sketch_spot(features: &[Value], target: &Value) -> Option<(usize, &'static str, usize, String)> {
    let kind = target.get("kind")?.as_str()?;
    let sketch = target.get("sketch")?.as_str()?;
    let (list, id_key) = match kind {
        "constraint" => ("constraints", "constraint"),
        "entity" => ("entities", "entity"),
        "pattern" => ("patterns", "pattern"),
        _ => return None,
    };
    let at = features.iter().position(|f| {
        f.get("id").and_then(Value::as_str) == Some(sketch) && f.get("type").and_then(Value::as_str) == Some("sketch")
    })?;
    let id = target.get(id_key)?.as_str()?;
    let items = features[at].get(list)?.as_array()?;
    let i = items.iter().position(|e| e.get("id").and_then(Value::as_str) == Some(id))?;
    let item = &items[i];
    let ty = item.get("type").and_then(Value::as_str).unwrap_or_default();
    let field = match kind {
        "constraint" => item.get("value").map(|_| "value".to_owned()),
        "entity" => target.get("field")?.as_str().filter(|f| lists(RIGID_ENTITY_NUM_FIELDS, ty, f)).map(str::to_owned),
        _ => target.get("field")?.as_str().filter(|f| lists(PATTERN_NUM_FIELDS, ty, f)).map(str::to_owned),
    }?;
    Some((at, list, i, field))
}

/// `resolveTarget`: whether a parameter's target still lands on a field, any of the four kinds.
pub fn target_resolves(features: &[Value], target: &Value) -> bool {
    match target.get("kind").and_then(Value::as_str) {
        Some("feature") => {
            match (target.get("feature").and_then(Value::as_str), target.get("field").and_then(Value::as_str)) {
                (Some(feature), Some(field)) => feature_target_resolves(features, feature, field),
                _ => false,
            }
        }
        _ => sketch_spot(features, target).is_some(),
    }
}

/// What a target of any kind holds now.
pub fn read_target<'a>(features: &'a [Value], target: &Value) -> Option<&'a Value> {
    if target.get("kind").and_then(Value::as_str) == Some("feature") {
        let id = target.get("feature")?.as_str()?;
        let f = features.iter().find(|f| f.get("id").and_then(Value::as_str) == Some(id))?;
        return read_field(f.as_object()?, target.get("field")?.as_str()?);
    }
    let (at, list, i, field) = sketch_spot(features, target)?;
    features[at].get(list)?.get(i)?.get(&field)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrote {
    Nothing,
    Feature,
    /// Written into this sketch, which wants a re-solve.
    Sketch(String),
}

/// `writeTarget` for any kind of target.
pub fn write_target(features: &mut [Value], target: &Value, value: f64) -> Wrote {
    if target.get("kind").and_then(Value::as_str) == Some("feature") {
        let (Some(feature), Some(field)) =
            (target.get("feature").and_then(Value::as_str), target.get("field").and_then(Value::as_str))
        else {
            return Wrote::Nothing;
        };
        return if write_feature_target(features, feature, field, value) { Wrote::Feature } else { Wrote::Nothing };
    }
    if !value.is_finite() {
        return Wrote::Nothing;
    }
    let Some((at, list, i, field)) = sketch_spot(features, target) else {
        return Wrote::Nothing;
    };
    let Some(item) = features[at].get_mut(list).and_then(|l| l.get_mut(i)).and_then(Value::as_object_mut) else {
        return Wrote::Nothing;
    };
    let v = coerce_for_field(&field, value);
    if item.get(&field).and_then(Value::as_f64) == Some(v) {
        return Wrote::Nothing;
    }
    item.insert(field, number(v));
    Wrote::Sketch(features[at].get("id").and_then(Value::as_str).unwrap_or_default().to_owned())
}
