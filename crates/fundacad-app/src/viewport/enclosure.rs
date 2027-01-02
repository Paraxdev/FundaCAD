//! What the three enclosure tools say in English, for the catalog to say in the reader's language.

use crate::i18n::sentences::Known;

/// How the plugin opens a message of each tool.
const LABELS: [&str; 3] = ["Screw boss: ", "Lip and groove: ", "Snap hook: "];

pub(crate) const REFUSALS: [Known; 63] = [
    (": the face picked on {body} is not flat", "toolbox.refused.notFlat"),
    ("must not be below 0", "toolbox.refused.belowZero"),
    ("the screw holes would cut {body} apart", "toolbox.refused.cutsApart"),
    ("the groove would cut {body} apart", "toolbox.refused.cutsApart"),
    ("the pocket would cut {body} apart", "toolbox.refused.cutsApart"),
    ("the floor has no corners to go by", "toolbox.refused.boss.noCorners"),
    ("posts {inset} mm from the walls do not fit this floor", "toolbox.refused.boss.insetFar"),
    ("place at least one post", "toolbox.refused.boss.none"),
    ("at most {most} posts in one step (got", "toolbox.refused.boss.many"),
    ("Screw boss: {lid} does not reach over every post", "toolbox.refused.boss.lidShort"),
    ("the underside of {lid} is not flat above every post", "toolbox.refused.boss.lidUneven"),
    (
        "Screw boss: {lid} is {thick} mm thick, the head of an {size} screw needs {needs} mm",
        "toolbox.refused.boss.lidThin",
    ),
    ("Screw boss: {lid} has more material above a screw hole", "toolbox.refused.boss.lidShut"),
    ("the top of {lid} is not flat where a screw head sits", "toolbox.refused.boss.lidTop"),
    ("no insert of size {size} is known", "toolbox.refused.boss.size"),
    ("no screw of size {size} is known", "toolbox.refused.boss.size"),
    (
        "a post {outer} mm across is too thin for a {bore} mm hole, make it at least {least} mm",
        "toolbox.refused.boss.thin",
    ),
    ("pick one flat floor", "toolbox.refused.boss.pickFloor"),
    ("pick a flat floor", "toolbox.refused.boss.pickFloor"),
    ("pick one face of the lid", "toolbox.refused.boss.pickLid"),
    ("the face picked on {lid} is not parallel to the floor", "toolbox.refused.boss.lidTilted"),
    ("Screw boss: {lid} is not above the floor", "toolbox.refused.boss.lidBelow"),
    ("two posts are {gap} mm apart, {outer} mm wide posts need more room", "toolbox.refused.boss.close"),
    ("the post is {high} mm high, the hole for {size} needs {needs} mm", "toolbox.refused.boss.short"),
    ("the foot radius must be smaller than the post is high, {high} mm", "toolbox.refused.boss.foot"),
    ("post {n} does not stand on {floor} with its whole foot, at {at}", "toolbox.refused.boss.offFloor"),
    ("something on {floor} is in the way above post {n}", "toolbox.refused.boss.blocked"),
    ("the posts do not hold on to {floor}", "toolbox.refused.boss.loose"),
    (
        "Screw boss: {wall} mm of wall is left around the hole, {size} holds well from {good} mm",
        "toolbox.refused.boss.weakWall",
    ),
    ("Lip and groove: both faces are on {body},", "toolbox.refused.lip.oneBody"),
    ("pick the rim that gets the lip, then", "toolbox.refused.lip.pick"),
    ("pick two rims", "toolbox.refused.lip.pick"),
    ("the two rims do not face each other", "toolbox.refused.lip.notFacing"),
    ("the two rims are {gap} mm apart, move {second} onto {first} first", "toolbox.refused.lip.apart"),
    ("the rim must be made of straight lines and round arcs", "toolbox.refused.lip.curved"),
    ("the rim is not closed all the way round", "toolbox.refused.lip.open"),
    ("the two rims do not lie on each other, move {second} onto {first}", "toolbox.refused.lip.offset"),
    (
        "the wall is {thick} mm thick, a lip of {lip} mm with {clearance} mm clearance needs {needs} mm",
        "toolbox.refused.lip.wallThin",
    ),
    ("the lip cannot follow the rim here", "toolbox.refused.lip.lipFollow"),
    ("the inner walls of {first} and {second} do not line up", "toolbox.refused.lip.innerOff"),
    ("the groove cannot follow the rim here", "toolbox.refused.lip.grooveFollow"),
    ("a hole or a notch in {body} lies where the lip has to stand", "toolbox.refused.lip.lipHole"),
    (
        "Lip and groove: {body} is {thick} mm thick, a lip of {lip} mm needs {needs} mm",
        "toolbox.refused.lip.grooveThin",
    ),
    ("a hole or a notch in {body} lies where the groove has to run", "toolbox.refused.lip.grooveHole"),
    ("something on {body} already stands where the lip has to go", "toolbox.refused.lip.blocked"),
    (
        "Lip and groove: {wall} mm of wall is left outside the groove, {good} mm or more prints well",
        "toolbox.refused.lip.wallLeft",
    ),
    ("an arm {length} mm long is too short to bend, make it at least {least} mm", "toolbox.refused.snap.armShort"),
    ("Snap hook: both faces are on {body},", "toolbox.refused.snap.oneBody"),
    ("pick the face the arm stands on", "toolbox.refused.snap.pick"),
    ("pick two faces", "toolbox.refused.snap.pick"),
    ("pick one face for the arm on {body}, not", "toolbox.refused.snap.oneArm"),
    ("two hooks would run into each other", "toolbox.refused.snap.collide"),
    ("something on {body} is in the way of the arm", "toolbox.refused.snap.armBlocked"),
    ("the arm would run into {body}, make it shorter", "toolbox.refused.snap.runsInto"),
    ("Snap hook: {body} leaves the arm no room to bend {catch} mm", "toolbox.refused.snap.noBend"),
    ("the wall picked on {body} is not square to the face the arm stands on", "toolbox.refused.snap.notSquare"),
    ("the face picked on {body} does not reach under the whole arm", "toolbox.refused.snap.reach"),
    ("the wall of {body} does not reach the hook {length} mm down the arm", "toolbox.refused.snap.wallLow"),
    ("the wall is {thick} mm thick, less than the catch of {catch} mm", "toolbox.refused.snap.wallThin"),
    (
        "the wall is {thick} mm thick, a pocket for a catch of {catch} mm needs {needs} mm",
        "toolbox.refused.snap.pocketThin",
    ),
    (
        "less than {least} mm of the wall is left beside the pocket for the hook to hold on to",
        "toolbox.refused.snap.shoulder",
    ),
    ("the pocket does not fit into the wall of {body} here", "toolbox.refused.snap.pocketFit"),
    (
        "closing it bends the arm to {strain} % strain, more than {over} should bear again and again",
        "toolbox.refused.snap.strain",
    ),
];

pub(crate) fn said(message: &str) -> Option<String> {
    LABELS.iter().any(|l| message.contains(l)).then(|| crate::i18n::sentences::said(&REFUSALS, message))?
}

#[cfg(test)]
#[path = "enclosure_tests.rs"]
mod tests;
