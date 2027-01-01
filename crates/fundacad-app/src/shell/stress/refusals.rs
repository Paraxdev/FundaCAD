//! Why the engine refuses a study, in the panel's words: FundaCAD 1's REFUSALS from stressWarnings.ts, and the refusals
//! the engine learned since.

#[cfg(test)]
#[path = "refusals_tests.rs"]
mod tests;

use super::verdict::{panel_message, sentence};
use crate::i18n::sentences::{found, Known};
use crate::i18n::{decimal_mark, t_with, tr, Arg};
use crate::viewport::refusal::plain;

type Args = Vec<(&'static str, Arg)>;

/// These say the thinnest wall and a fix themselves.
const MESHING: [Known; 11] = [
    ("the body could not be meshed, parts of the body are thinner than", "stress.refuse.thinWalls"),
    ("the body could not be meshed, the part is thinner than", "stress.refuse.tooThin"),
    ("the body could not be meshed, the part needs more than", "stress.refuse.tooBig"),
    ("the fixed face got no elements", "stress.refuse.fixedFace"),
    ("none of the fixed faces got any elements", "stress.refuse.fixedFaces"),
    ("a face of load {i} (loads[{_}]) got no elements", "stress.refuse.loadFace"),
    ("needs about {need} GB of memory, more than the {may} GB it may use", "stress.refuse.memory"),
    ("there is not enough memory to solve this mesh", "stress.refuse.noMemory"),
    ("its stiffness matrix is singular", "stress.refuse.notHeld"),
    ("the load is only on fixed faces", "stress.refuse.deadLoad"),
    ("every load is only on fixed faces", "stress.refuse.deadLoads"),
];

const STUDY: [Known; 26] = [
    ("the piece near ({at}) mm hangs on the rest by a single edge", "stress.refuse.hinged"),
    ("the piece near ({at}) mm is not connected to a fixed face", "stress.refuse.loose"),
    ("the body can still slide along {axis}, add", "stress.refuse.slides"),
    ("the body can still turn about the pin's axis through ({at}), add", "stress.refuse.turns"),
    ("the body can still turn about the hole's axis through ({at}), a slider", "stress.refuse.turns"),
    ("the body can still turn about the axis of its round slider face through ({at}), a", "stress.refuse.turns"),
    ("the body can still turn about the center of its ball-shaped slider face at ({at}), a", "stress.refuse.turns"),
    ("the body can still turn about an axis along {axis} through ({at}), add", "stress.refuse.turns"),
    ("the displacements are too large to compute", "stress.refuse.wayTooSoft"),
    ("spot {k} of support {i} (supports[{_}]) is not on", "stress.refuse.spotOff"),
    ("spot {k} of load {i} (loads[{_}]) is not on", "stress.refuse.spotOff"),
    ("support {i} (supports[{_}]) is pinned, which needs cylindrical faces", "stress.refuse.pinnedFace"),
    ("support {i} (supports[{_}) matches no face", "stress.request.missingFaces"),
    ("support {i} (supports[{_}) picks a face of", "stress.request.missingFaces"),
    ("support {i} (supports[{_}) could not be resolved", "stress.request.missingFaces"),
    ("load {i} (loads[{_}) matches no face", "stress.request.missingFaces"),
    ("load {i} (loads[{_}) picks a face of", "stress.request.missingFaces"),
    ("load {i} (loads[{_}) could not be resolved", "stress.request.missingFaces"),
    (" is {n} separate solids, the analysis takes one", "stress.refuse.pieces"),
    ("the analysis needs a solid that faces outward", "stress.refuse.insideOut"),
    ("is not a solid, it has no volume to analyze", "stress.refuse.notSolid"),
    ("so it has no inside to analyze", "stress.refuse.notSolid"),
    ("the analysis needs one closed solid", "stress.refuse.notSolid"),
    (" encloses no volume", "stress.refuse.notSolid"),
    ("there is no body '{_}', the bodies are", "stress.request.noBody"),
    ("the document has no bodies to analyze", "stress.request.noBody"),
];

/// "1.500, 0, 2" as the language lists it.
fn point(at: &str) -> String {
    if decimal_mark() == ',' {
        at.replace(", ", "; ").replace('.', ",")
    } else {
        at.to_owned()
    }
}

fn arg(name: &'static str, value: &str) -> (&'static str, Arg) {
    let said = match (name, value.parse::<u64>()) {
        ("i" | "k" | "n", Ok(n)) => n.into(),
        ("at", _) => point(value).into(),
        ("axis", _) if value.starts_with('(') => format!("({})", point(value.trim_matches(['(', ')']))).into(),
        _ => value.replace('.', &decimal_mark().to_string()).into(),
    };
    (name, said)
}

fn told(table: &[Known], message: &str) -> Option<(&'static str, &'static str, Args)> {
    let (shape, key, values) = found(table, message)?;
    Some((shape, key, values.into_iter().map(|(name, v)| arg(name, v)).collect()))
}

fn study(message: &str) -> Option<String> {
    let (shape, key, mut args) = told(&STUDY, message)?;
    let has = |word: &str| shape.contains(word);
    args.push(("owner", if has("support {i}") { "support" } else { "load" }.into()));
    match key {
        "stress.refuse.turns" => {
            let about = [("pin's", "pin"), ("hole's", "hole"), ("ball", "ball"), ("round", "round")];
            args.push(("about", about.iter().find(|a| has(a.0)).map_or("axis", |a| a.1).into()));
        }
        "stress.request.missingFaces" => args.push(("k", 1.into())),
        _ => {}
    }
    Some(t_with(key, &args))
}

fn of_study(message: &str, finer: bool) -> String {
    let wall = message.split_once(", the thinnest wall is about ").and_then(|(body, wall)| {
        let (thickness, at) = wall.strip_suffix(") mm")?.split_once(" mm thick, near (")?;
        Some((body, thickness, at))
    });
    let body = wall.map_or(message, |w| w.0);
    let Some((_, key, mut args)) = told(&MESHING, body) else {
        return study(body).unwrap_or_else(|| sentence(&panel_message(&plain(message))));
    };
    args.extend([("wall", Arg::from(wall.is_some())), ("fix", Arg::from(!finer))]);
    if let Some((_, thickness, at)) = wall {
        args.extend([arg("thickness", thickness), arg("at", at)]);
    }
    t_with(key, &args)
}

/// `finer` when a run with finer detail is offered beside it, which is the fix then.
pub fn refusal(message: &str, finer: bool) -> String {
    let failed = found(&[(", note that {lead} failed, the first{_}: {reason}", "stress.refuse.failedToo")], message);
    let Some((_, key, values)) = failed else { return of_study(message, finer) };
    let value = |name| values.iter().find(|v| v.0 == name).map_or("", |v| v.1);
    let n = value("lead").split(' ').next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(1);
    let study = message.split(", note that ").next().unwrap_or(message);
    tr!(key, message = of_study(study, finer), n = n, reason = sentence(&plain(value("reason"))))
}
