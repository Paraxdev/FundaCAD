//! The colors an imported file gave its parts and faces, worn as materials of the document. FundaCAD 1's
//! adoptImportedColors with the choice of document/faceColors.ts between a part's own color and its faces'.

#[cfg(test)]
#[path = "import_colors_tests.rs"]
mod tests;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use fundacad_core::face_colors::decode_value;
use gpui::Context;
use serde_json::{json, Map, Value};

use super::import_looks::Looks;
use super::material::{self, as_hex, Doc, Finish};
use super::material_groups::GROUP_KEY;
use super::scene::Body;
use super::Viewport;
use crate::i18n;

/// Note: SolidWorks writes this lavender on parts nobody colored.
const UNCHOSEN: u32 = 0xcad1ee;

const NAMES: [(&str, u32); 12] = [
    ("items.importColors.black", 0x1a1a1a),
    ("items.importColors.white", 0xf0f0f0),
    ("items.importColors.gray", 0x808080),
    ("items.importColors.red", 0xd23b30),
    ("items.importColors.orange", 0xe07a1f),
    ("items.importColors.yellow", 0xe0c020),
    ("items.importColors.green", 0x3aa04a),
    ("items.importColors.cyan", 0x30b0b8),
    ("items.importColors.blue", 0x3050c8),
    ("items.importColors.purple", 0x7a3fb0),
    ("items.importColors.pink", 0xd88098),
    ("items.importColors.brown", 0x8a5a30),
];

/// Which color wins where a file colors a part and its faces differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Bodies,
    Faces,
}

fn features(doc: &Doc) -> impl Iterator<Item = &Value> {
    doc.get("features").and_then(Value::as_array).into_iter().flatten()
}

/// The colors one import feature holds: by the nodes of an assembly, or one for the whole file.
struct Tree {
    own: Vec<Option<u32>>,
    nearest: Vec<Option<u32>>,
    whole: Option<u32>,
}

fn field(v: &Value, key: &str) -> Option<u32> {
    v.get(key).and_then(as_hex)
}

impl Tree {
    fn of(feature: &Value) -> Self {
        let nodes = feature.get("nodes").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let own: Vec<Option<u32>> = nodes.iter().map(|n| field(n, "color")).collect();
        let parent = |i: usize| nodes[i].get("parent").and_then(Value::as_u64).map(|p| p as usize);
        let nearest = (0..nodes.len())
            .map(|start| {
                let up = std::iter::successors(Some(start), |&i| parent(i).filter(|&p| p < nodes.len()));
                up.take(nodes.len()).find_map(|i| own[i])
            })
            .collect();
        Self { own, nearest, whole: field(feature, "color").filter(|_| nodes.is_empty()) }
    }
}

/// The colors the imports of a document hold, by feature.
pub struct Trees(HashMap<String, Tree>);

impl Trees {
    pub fn of(doc: &Doc) -> Self {
        Self::only(doc, |_| true)
    }

    fn only(doc: &Doc, wanted: impl Fn(&Value) -> bool) -> Self {
        let imports = features(doc).filter(|f| f["type"] == "import" && wanted(f));
        Self(imports.filter_map(|f| Some((f["id"].as_str()?.to_string(), Tree::of(f)))).collect())
    }

    /// The import `body` came from, with its node of an assembly.
    fn home(&self, body: &Body) -> Option<(&Tree, Option<usize>)> {
        if self.0.is_empty() {
            return None;
        }
        if let Some((feature, node)) =
            body.fields.get("nodeRef").and_then(Value::as_str).and_then(|r| r.rsplit_once('/'))
        {
            return Some((self.0.get(feature)?, node.parse().ok()));
        }
        let mut last = None;
        body.face_owners.iter().flatten().find_map(|o| {
            let seen = last.replace(o) == Some(o);
            if seen { None } else { self.0.get(o) }.map(|t| (t, None))
        })
    }
}

/// What the file colored one body.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    /// The part's or product's own color, None where it has none or nobody chose it.
    own: Option<u32>,
    /// The color of the part as a whole, whoever it comes from.
    whole: Option<u32>,
    /// By face number, empty where a later step changed how many faces the body has.
    faces: Vec<Option<u32>>,
    /// The color of the most faces.
    most: Option<u32>,
}

/// The colors a body and the faces that differ from it wear.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pick {
    pub body: Option<u32>,
    pub faces: Vec<(u32, u32)>,
}

pub fn found(trees: &Trees, body: &Body) -> Option<Found> {
    let (tree, node) = trees.home(body)?;
    let part = body.fields.get("partColor").and_then(as_hex);
    let of = |list: &[Option<u32>]| node.and_then(|n| list.get(n).copied().flatten());
    let chosen = |c: &u32| *c != UNCHOSEN;
    let packed = body.fields.get("faceColors");
    let runs = packed.and_then(|p| p.get("runs")).and_then(Value::as_array);
    let count: usize = runs.into_iter().flatten().filter_map(|r| r[0].as_u64()).map(|n| n as usize).sum();
    let mut faces: Vec<Option<u32>> = match count <= MAX_FACES {
        true => decode_value(packed, count).iter().map(|c| as_hex(&json!(c.as_deref()?))).collect(),
        false => Vec::new(),
    };
    let most = most(&faces);
    if body.fields.get("faceCount").and_then(Value::as_u64) != Some(count as u64) {
        faces.clear();
    }
    let found = Found {
        own: part.filter(chosen).or(of(&tree.own).filter(chosen)),
        whole: part.or(of(&tree.nearest)).or(tree.whole),
        faces,
        most,
    };
    (found.whole.or(found.most).is_some()).then_some(found)
}

/// More faces than any body holds, for a packed run length no engine wrote.
const MAX_FACES: usize = 10_000_000;

fn most(faces: &[Option<u32>]) -> Option<u32> {
    let mut tally: HashMap<u32, (usize, usize)> = HashMap::new();
    for (i, c) in faces.iter().enumerate().filter_map(|(i, c)| Some((i, (*c)?))) {
        tally.entry(c).or_insert((0, i)).0 += 1;
    }
    tally.into_iter().max_by_key(|(_, (n, first))| (*n, std::cmp::Reverse(*first))).map(|(c, _)| c)
}

impl Found {
    pub fn pick(&self, source: Source) -> Pick {
        if let Some(own) = self.own.filter(|_| source == Source::Bodies) {
            return Pick { body: Some(own), faces: Vec::new() };
        }
        let body = self.most.or(self.whole);
        let faces = self.faces.iter().enumerate();
        let faces = faces.filter_map(|(i, c)| Some((i as u32, c.filter(|c| Some(*c) != body)?))).collect();
        Pick { body, faces }
    }

    fn holds(&self, color: u32) -> bool {
        [self.own, self.whole, self.most].contains(&Some(color)) || self.faces.contains(&Some(color))
    }
}

/// What the documents materials of imported colors are called, looked up ahead of an edit, which may run on another
/// thread than the app's language.
#[derive(Clone)]
struct Words {
    group: String,
    names: Vec<(String, u32)>,
}

impl Words {
    fn now() -> Self {
        let names = NAMES.iter().map(|(key, color)| (i18n::t(key), *color)).collect();
        Self { group: i18n::t("items.importColors.title"), names }
    }

    fn of(&self, color: u32) -> &str {
        let far =
            |c: u32| [16, 8, 0].map(|s| ((c >> s & 255) as i64 - (color >> s & 255) as i64).pow(2)).iter().sum::<i64>();
        self.names.iter().min_by_key(|(_, c)| far(*c)).map_or("", |(n, _)| n)
    }
}

/// The color of a material that is nothing but one, so an imported color can share it.
fn bare(m: &Value, lib: &[Value]) -> Option<u32> {
    let own = material::own_finish(m).filter(|f| *f == Finish::plain(f.base_color))?;
    (material::finish_in(m, lib)? == own).then_some(own.base_color)
}

/// The library's material of each color, the missing ones added to it.
fn materials(lib: &mut Vec<Value>, colors: impl IntoIterator<Item = u32>, words: &Words) -> HashMap<u32, String> {
    let mut out: HashMap<u32, String> = HashMap::new();
    for m in lib.iter() {
        if let (Some(c), Some(id)) = (bare(m, lib), material::id_of(m)) {
            out.entry(c).or_insert_with(|| id.to_string());
        }
    }
    let mut ids: HashSet<String> = lib.iter().filter_map(material::id_of).map(str::to_string).collect();
    let mut names: HashSet<String> = lib.iter().map(|m| material::name_of(m).to_lowercase()).collect();
    let mut next: HashMap<&str, usize> = HashMap::new();
    for c in colors {
        if out.contains_key(&c) {
            continue;
        }
        let word = words.of(c);
        let n = next.entry(word).or_insert(1);
        let name = loop {
            let name = if *n == 1 { word.to_string() } else { format!("{word} {n}") };
            *n += 1;
            if names.insert(name.to_lowercase()) {
                break name;
            }
        };
        let id = material::unique_id(&material::slug_id(&format!("imported {c:06x}")), &ids);
        ids.insert(id.clone());
        lib.push(json!({"id": id, "name": name, "color": format!("#{c:06x}"), GROUP_KEY: words.group}));
        out.insert(c, id);
    }
    out
}

/// Dresses each body in its pick, in place of what its faces wore.
fn dress(doc: &mut Doc, picks: &[(String, Pick)], words: &Words) {
    let picks: Vec<&(String, Pick)> = picks.iter().filter(|(_, p)| p.body.is_some() || !p.faces.is_empty()).collect();
    if picks.is_empty() {
        return;
    }
    let colors = picks.iter().flat_map(|(_, p)| p.body.into_iter().chain(p.faces.iter().map(|f| f.1)));
    let by_color = materials(material::library_mut(doc), colors, words);
    let bodies: HashSet<&str> = picks.iter().map(|(b, _)| b.as_str()).collect();
    drop_faces(doc, |body, _| bodies.contains(body));
    for (body, pick) in picks {
        if let Some(c) = pick.body {
            object(doc, material::ASSIGN_KEY).insert(body.clone(), json!(by_color[&c]));
        }
        for (face, c) in &pick.faces {
            object(doc, material::FACE_KEY).insert(material::face_key(body, *face), json!(by_color[c]));
        }
    }
    material::settle_library(doc);
}

pub(super) fn object<'a>(doc: &'a mut Doc, key: &str) -> &'a mut Map<String, Value> {
    let held = doc.entry(key).or_insert_with(|| json!({}));
    if !held.is_object() {
        *held = json!({});
    }
    held.as_object_mut().expect("just made")
}

pub(super) fn drop_faces(doc: &mut Doc, gone: impl Fn(&str, &Value) -> bool) {
    let mut keys = HashSet::new();
    if let Some(map) = doc.get_mut(material::FACE_KEY).and_then(Value::as_object_mut) {
        map.retain(|k, v| {
            let drop = material::parse_face_key(k).is_some_and(|(b, _)| gone(b, v));
            if drop {
                keys.insert(k.clone());
            }
            !drop
        });
    }
    if let Some(prints) = doc.get_mut(material::PRINTS_KEY).and_then(Value::as_object_mut) {
        prints.retain(|k, _| !keys.contains(k));
    }
}

/// Whether a use, a body and the id of its material, holds nothing but a color of the body's file.
fn imported<'a>(doc: &Doc, of: &'a HashMap<String, Found>) -> impl Fn(&str, &Value) -> bool + 'a {
    let lib = material::library(Some(doc));
    let colors: HashMap<String, u32> =
        lib.iter().filter_map(|m| Some((material::id_of(m)?.to_string(), bare(m, &lib)?))).collect();
    move |body, id| {
        let color = id.as_str().and_then(|id| colors.get(id));
        color.zip(of.get(body)).is_some_and(|(c, f)| f.holds(*c))
    }
}

fn wears(doc: &Doc, of: &HashMap<String, Found>) -> bool {
    let imported = imported(doc, of);
    let map = |key: &str| doc.get(key).and_then(Value::as_object).into_iter().flatten();
    map(material::ASSIGN_KEY).any(|(body, id)| imported(body, id))
        || map(material::FACE_KEY)
            .any(|(k, id)| material::parse_face_key(k).is_some_and(|(body, _)| imported(body, id)))
}

fn undress(doc: &mut Doc, of: &HashMap<String, Found>) {
    let imported = imported(doc, of);
    material::library_mut(doc);
    if let Some(map) = doc.get_mut(material::ASSIGN_KEY).and_then(Value::as_object_mut) {
        map.retain(|body, id| !imported(body, id));
    }
    drop_faces(doc, imported);
    material::settle_library(doc);
}

/// What the menu of bodies with imported colors offers.
#[derive(Debug, PartialEq)]
pub struct Offer {
    /// The file colors a part and its faces differently, so the two can be told apart.
    pub differs: bool,
    /// A body wears one of its imported colors.
    pub worn: bool,
}

/// An import whose colors wait for the build that brings its bodies.
struct Waiting {
    feature: String,
    geom: Option<Value>,
    /// Its undo step.
    key: String,
    /// The materials of a mesh file, worn in place of its colors.
    looks: Option<Looks>,
}

/// What a build's bodies get put on.
type Dressing = Arc<dyn Fn(&mut Doc) + Send + Sync>;

impl Waiting {
    fn is(&self, f: &Value) -> bool {
        f["id"] == self.feature.as_str() && f["type"] == "import" && f.get("geom") == self.geom.as_ref()
    }
}

#[derive(Default)]
pub struct ImportColors {
    waiting: Vec<Waiting>,
    /// How many of the document's changes were colors put on after a build.
    late: u64,
}

impl Viewport {
    /// Appends what an import gave as one undo step, its colors put on in the same step once the build holds them.
    pub fn add_imported(
        &mut self,
        features: Vec<Value>,
        looks: Option<Looks>,
        cx: &mut Context<Self>,
    ) -> Result<Option<u64>, String> {
        let colored = |f: &&Value| {
            let holds = || ["color", "parts", "nodes"].iter().any(|k| f.get(*k).is_some());
            f["type"] == "import" && (looks.is_some() || holds())
        };
        let waiting = features.iter().find(colored).map(|f| Waiting {
            feature: f["id"].as_str().unwrap_or_default().to_string(),
            geom: f.get("geom").cloned(),
            key: format!("import {} {}", f["id"], f["geom"]),
            looks: looks.clone(),
        });
        let key = waiting.as_ref().map(|w| w.key.clone());
        let added = self.edit_step(key, None, move |d| crate::shell::append_features(d, &features), cx)?;
        self.undo.close();
        self.import_colors.waiting.extend(waiting);
        Ok(added)
    }

    /// `changes` without the colors that came with a build.
    pub fn own_changes(&self) -> u64 {
        self.changes() - self.import_colors.late
    }

    /// Dresses the bodies of the imports that waited for this build. An open tool or sketch puts the document back
    /// when it is given up, so they go on waiting for it.
    pub(super) fn adopt_import_colors(&mut self) {
        if self.import_colors.waiting.is_empty() || self.busy() || self.freeform.is_some() {
            return;
        }
        let waiting = std::mem::take(&mut self.import_colors.waiting);
        for w in waiting {
            let Some(session) = self.session.as_mut() else { return };
            let trees = Trees::only(&session.doc, |f| w.is(f));
            let came: Vec<&Arc<Body>> = self.built.iter().filter(|b| trees.home(b).is_some()).collect();
            if came.is_empty() {
                self.import_colors.waiting.push(w);
                continue;
            }
            let words = Words::now();
            let put: Dressing = match w.looks.clone() {
                Some(looks) => {
                    let bodies: Vec<_> = came.into_iter().map(|b| (b.id.clone(), b.face_owners.len())).collect();
                    Arc::new(move |d| looks.put(d, &bodies, &words.group))
                }
                None => {
                    let pick = |b: &Arc<Body>| Some((b.id.clone(), found(&trees, b)?.pick(Source::Bodies)));
                    let picks: Vec<(String, Pick)> = came.into_iter().filter_map(pick).collect();
                    if picks.is_empty() {
                        continue;
                    }
                    Arc::new(move |d| dress(d, &picks, &words))
                }
            };
            let puts = put.clone();
            let edited = session.edit_as(
                move |d| {
                    puts(d);
                    Ok(())
                },
                true,
            );
            match edited {
                Ok(None) => {}
                Ok(Some(_)) => {
                    self.win.changes += 1;
                    self.import_colors.late += 1;
                    self.undo.amend(&w.key, false, |d| {
                        if features(d).any(|f| w.is(f)) {
                            put(d);
                        }
                    });
                }
                Err(e) => log::warn!("the colors of an import were not put on: {e}"),
            }
        }
        self.follow_edited_faces();
    }

    fn found_colors(&self, bodies: &[String]) -> HashMap<String, Found> {
        let Some(doc) = self.doc() else { return HashMap::new() };
        let trees = Trees::of(doc);
        let wanted: HashSet<&str> = bodies.iter().map(String::as_str).collect();
        let built = self.built.iter().filter(|b| wanted.contains(b.id.as_str()));
        built.filter_map(|b| Some((b.id.clone(), found(&trees, b)?))).collect()
    }

    /// None when the files colored none of `bodies`.
    pub fn import_colors_of(&self, bodies: &[String]) -> Option<Offer> {
        let found = self.found_colors(bodies);
        if found.is_empty() {
            return None;
        }
        let differs = found.values().any(|f| f.pick(Source::Bodies) != f.pick(Source::Faces));
        Some(Offer { differs, worn: wears(self.doc()?, &found) })
    }

    /// Puts the imported colors of `bodies` on, or takes them off for None, as one undo step.
    pub fn set_import_colors(&mut self, bodies: &[String], source: Option<Source>, cx: &mut Context<Self>) {
        let found = self.found_colors(bodies);
        let words = Words::now();
        let picks: Option<Vec<(String, Pick)>> =
            source.map(|s| found.iter().map(|(b, f)| (b.clone(), f.pick(s))).collect());
        let edited = self.edit_step(
            None,
            Some(i18n::t("items.importColors.title")),
            move |d| {
                match &picks {
                    Some(picks) => dress(d, picks, &words),
                    None => undress(d, &found),
                }
                Ok(())
            },
            cx,
        );
        if let Err(e) = edited {
            log::warn!("the imported colors were not changed: {e}");
        }
    }
}
