use gpui::{App, Context};
use serde_json::{Map, Value};

use super::patch_marks::MISSES;
use super::refusal::plain;
use crate::i18n::{t, tr};
use crate::plugins::Found;

/// A build problem of one feature, for History to mark its step.
#[derive(Clone, Debug, PartialEq)]
pub struct FeatureIssue {
    pub feature_id: String,
    pub message: String,
    /// The feature built, but not all of it: a mesh pass left faces plain, or the engine skipped an unknown type.
    pub warning: bool,
    /// A warning that is an engine advisory with a reason, shown as a note.
    pub note: bool,
}

/// The issues a rebuild reported, from its `featureErrors`, `skippedFeatures` and `diagnostics`.
pub fn of_result(result: &Map<String, Value>) -> Vec<FeatureIssue> {
    let list = |key| result.get(key).and_then(Value::as_array).into_iter().flatten();
    let issue = |e: &Value, warning: bool| {
        Some(FeatureIssue {
            feature_id: e.get("feature_id")?.as_str()?.to_owned(),
            message: plain(e.get("message").and_then(Value::as_str).unwrap_or_default()),
            warning,
            note: false,
        })
    };
    let errors =
        list("featureErrors").filter_map(|e| issue(e, e.get("code").and_then(Value::as_str) == Some("mesh-pass")));
    let skipped = list("skippedFeatures")
        .filter_map(|e| Some(FeatureIssue { message: t("feature.note.unknownType"), ..issue(e, true)? }));
    let mut out: Vec<FeatureIssue> = errors.chain(skipped).collect();
    out.extend(advisories(result, &out));
    out
}

/// The engine's message for the step `id` when a rebuild refused it.
pub(super) fn error_of(result: &Map<String, Value>, id: &str) -> Option<String> {
    let errors = result.get("featureErrors")?.as_array()?;
    let own = errors.iter().find(|e| e["feature_id"] == id && e["code"] != "mesh-pass")?;
    own["message"].as_str().map(str::to_owned)
}

/// One note per feature, none for a failed one: the first reason, then every other coded advisory on a line of its own.
/// A coded advisory replaces one from a lossy match, since it says what was built.
fn advisories(result: &Map<String, Value>, issues: &[FeatureIssue]) -> Vec<FeatureIssue> {
    let mut out: Vec<(FeatureIssue, bool)> = Vec::new();
    for d in result.get("diagnostics").and_then(Value::as_array).into_iter().flatten() {
        let (Some(id), Some(reason)) =
            (d.get("feature_id").and_then(Value::as_str), d.get("reason").and_then(Value::as_str))
        else {
            continue;
        };
        if reason.is_empty() || issues.iter().any(|i| i.feature_id == id && !i.warning) {
            continue;
        }
        let code = d.get("code").and_then(Value::as_str).unwrap_or_default();
        let coded = !code.is_empty();
        let lossy = d.get("lossy").and_then(Value::as_bool) == Some(true) && !coded;
        let message = match code {
            "wallFillsHole" => t("tool.rib.fillsHole"),
            "wallLeavesLineOut" => t("tool.rib.leavesLineOut"),
            "wallLineInside" => t("tool.rib.lineInside"),
            "wallStopsShort" => t("tool.rib.stopsShort"),
            MISSES => {
                let all = result.get("diagnostics").and_then(Value::as_array).into_iter().flatten();
                tr!("feature.note.patchMisses", n = all.filter(|o| o["code"] == code && o["feature_id"] == id).count())
            }
            "patchStaysOpen" => t("feature.note.patchStaysOpen"),
            "blendOverrun" => blend_overrun(reason),
            "blendCrease" => {
                let n = reason.split_once("crease at ").and_then(|(_, r)| r.split(' ').next()?.parse::<usize>().ok());
                tr!("feature.note.blendCrease", n = n.unwrap_or(1))
            }
            "fontMissing" => match reason.split('"').nth(1) {
                Some(font) => tr!("feature.note.fontMissing", font = font),
                None => plain(reason),
            },
            "unknownOption" => match reason.split('"').nth(1) {
                Some(value) => tr!("feature.note.unknownOption", value = value),
                None => plain(reason),
            },
            _ => plain(reason),
        };
        let issue = FeatureIssue { feature_id: id.to_owned(), message, warning: true, note: true };
        match out.iter_mut().find(|(i, _)| i.feature_id == id) {
            Some(slot) if coded && slot.1 => *slot = (issue, lossy),
            Some((had, _)) if coded && !had.message.lines().any(|l| l == issue.message) => {
                had.message = format!("{}\n{}", had.message, issue.message);
            }
            Some(_) => {}
            None => out.push((issue, lossy)),
        }
    }
    out.into_iter().map(|(i, _)| i).collect()
}

/// The engine names the blend and the size that fits only in its reason.
fn blend_overrun(reason: &str) -> String {
    let kind = if reason.contains("mm the chamfer runs past") { "chamfer" } else { "fillet" };
    let (fits, size, size2) = crate::edgedrag::fits_args(reason);
    tr!("feature.note.blendOverrun", kind = kind, fits = fits, size = size, size2 = size2)
}

/// A step the engine skipped says which plugin it needs, when one found here owns its type and does not run.
pub fn name_missing(issues: &mut [FeatureIssue], type_of: impl Fn(&str) -> Option<String>, found: &[Found], cx: &App) {
    for i in issues.iter_mut().filter(|i| i.warning && !i.note) {
        let Some(ty) = type_of(&i.feature_id) else { continue };
        let owner = found.iter().find(|f| f.manifest.feature_types.contains(&ty));
        if let Some(f) = owner.filter(|f| !crate::plugins::ready(cx, &f.manifest.id)) {
            let plugin = f.manifest.name_in(&crate::i18n::language()).to_owned();
            i.message = tr!("feature.note.needsPlugin", plugin = plugin);
        }
    }
}

/// What the engine said in its own words, so the issues can be worded again in another language.
#[derive(Default)]
pub(super) struct Reported {
    result: Map<String, Value>,
    /// Failures after that result, a step and the engine's message.
    pub failed: Vec<(String, String)>,
    /// The step whose missing depth is not an error yet.
    quiet: Option<String>,
    /// The engine's message behind the one in the view, and that one.
    shown: Option<(String, String)>,
    /// Edges a patch misses. A running pick rolls the model back to before its step, these stay from the build before it.
    pub misses: Vec<Value>,
}

impl super::Viewport {
    /// Takes the issues of a rebuild, except of the step `quiet`.
    pub(super) fn issues_built(&mut self, result: &Map<String, Value>, quiet: Option<String>, cx: &App) {
        let kept = ["featureErrors", "skippedFeatures", "diagnostics"];
        let misses = match self.arm() {
            Some(_) => std::mem::take(&mut self.reported.misses),
            None => {
                let all = result.get("diagnostics").and_then(Value::as_array).into_iter().flatten();
                all.filter(|d| d["code"] == MISSES).cloned().collect()
            }
        };
        let result = kept.iter().filter_map(|k| Some((k.to_string(), result.get(*k)?.clone()))).collect();
        self.reported = Reported { result, quiet, shown: self.reported.shown.take(), misses, ..Default::default() };
        self.word_issues(cx);
    }

    pub(super) fn issue_failed(&mut self, id: &str, message: &str) {
        failed(&mut self.issues, id, message);
        self.reported.failed.push((id.to_owned(), message.to_owned()));
    }

    /// Shows the engine's message over the view.
    pub(super) fn show_failure(&mut self, message: &str) {
        let worded = plain(message);
        self.reported.shown = Some((message.to_owned(), worded.clone()));
        self.message = Some(worded);
    }

    fn word_issues(&mut self, cx: &App) {
        self.issues = of_result(&self.reported.result);
        self.issues.retain(|i| Some(&i.feature_id) != self.reported.quiet.as_ref());
        for (id, message) in &self.reported.failed {
            failed(&mut self.issues, id, message);
        }
        self.name_missing_plugins(cx);
    }

    /// The language changed.
    pub fn reword_issues(&mut self, cx: &mut Context<Self>) {
        self.word_issues(cx);
        if let Some((raw, _)) = self.reported.shown.take().filter(|(_, w)| self.message.as_ref() == Some(w)) {
            self.show_failure(&raw);
        }
        cx.notify();
    }

    fn name_missing_plugins(&mut self, cx: &App) {
        let Some(session) = &self.session else { return };
        let type_of = |id: &str| crate::tools::feature(&session.doc, id)?.get("type")?.as_str().map(str::to_owned);
        name_missing(&mut self.issues, type_of, &crate::plugins::found(cx), cx);
    }
}

/// A failed rebuild keeps the last mesh, so the issues it had stay and the failing feature gets an error.
pub fn failed(issues: &mut Vec<FeatureIssue>, feature_id: &str, message: &str) {
    issues.retain(|i| i.feature_id != feature_id);
    issues.push(FeatureIssue {
        feature_id: feature_id.to_owned(),
        message: plain(message),
        warning: false,
        note: false,
    });
}

#[cfg(test)]
#[path = "issues_tests.rs"]
mod tests;
