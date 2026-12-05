//! The commands this build has: file, edit, view and help.

use gpui::*;

use super::{register, set_enabled, Group};
use crate::files::{self, Files};
use crate::i18n::{tr, Label, LabelArgs};
use crate::overlay::{self, Toast};
use crate::viewport::{StepDir, View, Viewport};

const MANUAL_URL: &str = "https://fundacad.dev/dev/";
const ISSUES_URL: &str = "https://github.com/Paraxdev/fundacad/issues";
const IDEA_URL: &str = "https://github.com/Paraxdev/fundacad/issues/new?template=idea.yml";

pub fn install(viewport: &Entity<Viewport>, files: &Entity<Files>, cx: &mut App) {
    #[cfg(feature = "shot")]
    crate::viewport::shot_pick::hold(viewport);
    #[cfg(feature = "shot")]
    crate::shell::offset_total::install_shot(cx);
    let f = files.clone();
    register(cx, "new", Label::Command("command.new"), Group::File, move |w, cx| files::new(f.clone(), w, cx));
    let f = files.clone();
    register(cx, "open", Label::Command("command.open"), Group::File, move |w, cx| files::open(f.clone(), w, cx));
    let f = files.clone();
    register(cx, "save", Label::Command("command.save"), Group::File, move |w, cx| {
        files::save(f.clone(), false, w, cx)
    });
    let f = files.clone();
    register(cx, "save-as", Label::Command("command.saveAs"), Group::File, move |w, cx| {
        files::save(f.clone(), true, w, cx)
    });

    let v = viewport.clone();
    register(cx, "undo", Label::Command("command.undo"), Group::Edit, move |_, cx| v.update(cx, |v, cx| v.undo(cx)));
    let v = viewport.clone();
    set_enabled(cx, "undo", move |cx| v.read(cx).can_undo());
    let v = viewport.clone();
    register(cx, "redo", Label::Command("command.redo"), Group::Edit, move |_, cx| v.update(cx, |v, cx| v.redo(cx)));
    let v = viewport.clone();
    set_enabled(cx, "redo", move |cx| v.read(cx).can_redo());
    register(cx, "palette", Label::Key("palette.title"), Group::Edit, overlay::toggle_palette);
    register(cx, "find", Label::Command("command.find"), Group::Edit, overlay::toggle_palette);
    // Escape closes whatever is open before it reaches here, then the key light aim or a view cube face pick.
    let v = viewport.clone();
    register(cx, "escape", Label::Key("common.cancel"), Group::Edit, move |_, cx| {
        v.update(cx, |v, cx| {
            if v.key_aiming() {
                v.cancel_key_aim(cx);
            } else {
                v.cancel_cube_pick(cx);
            }
        });
    });

    let v = viewport.clone();
    register(cx, "fit", Label::Command("command.fit"), Group::View, move |_, cx| v.update(cx, |v, cx| v.fit_view(cx)));
    let v = viewport.clone();
    register(cx, "reset-camera", Label::Command("command.resetCamera"), Group::View, move |_, cx| {
        v.update(cx, |v, cx| v.reset_camera(cx))
    });
    let views: [(&str, LabelArgs, View); 7] = [
        ("front", &[("view", "front")], View::Front),
        ("back", &[("view", "back")], View::Back),
        ("left", &[("view", "left")], View::Left),
        ("right", &[("view", "right")], View::Right),
        ("top", &[("view", "top")], View::Top),
        ("bottom", &[("view", "bottom")], View::Bottom),
        ("iso", &[("view", "iso")], View::Iso),
    ];
    for (id, args, view) in views {
        let v = viewport.clone();
        register(cx, id, Label::With("view.command", args), Group::View, move |_, cx| {
            v.update(cx, |v, cx| v.look_from(view, cx))
        });
    }
    let steps: [(&str, &str, LabelArgs, StepDir, bool); 8] = [
        ("view-step-left", "shortcuts.action.turnLeft", &[("deg", "15")], StepDir::Left, false),
        ("view-step-right", "shortcuts.action.turnRight", &[("deg", "15")], StepDir::Right, false),
        ("view-step-up", "shortcuts.action.tiltUp", &[("deg", "15")], StepDir::Up, false),
        ("view-step-down", "shortcuts.action.tiltDown", &[("deg", "15")], StepDir::Down, false),
        ("view-step-left-fine", "shortcuts.action.turnLeft", &[("deg", "5")], StepDir::Left, true),
        ("view-step-right-fine", "shortcuts.action.turnRight", &[("deg", "5")], StepDir::Right, true),
        ("view-step-up-fine", "shortcuts.action.tiltUp", &[("deg", "5")], StepDir::Up, true),
        ("view-step-down-fine", "shortcuts.action.tiltDown", &[("deg", "5")], StepDir::Down, true),
    ];
    for (id, key, args, dir, fine) in steps {
        let v = viewport.clone();
        register(cx, id, Label::With(key, args), Group::View, move |_, cx| {
            v.update(cx, |v, cx| v.step_view(dir, fine, cx))
        });
    }

    register(cx, "manual", Label::Command("command.manual"), Group::Help, |_, cx| cx.open_url(MANUAL_URL));
    register(cx, "issues", Label::Key("menu.help.issueTracker"), Group::Help, |_, cx| cx.open_url(ISSUES_URL));
    register(cx, "suggest-idea", Label::Key("menu.help.suggestIdea"), Group::Help, |_, cx| cx.open_url(IDEA_URL));
    register(cx, "about", Label::With("menu.help.about", &[("name", "FundaCAD 2")]), Group::Help, |_, cx| {
        overlay::toast(
            cx,
            Toast::info(format!("FundaCAD 2, {}", tr!("updates.version", version = env!("CARGO_PKG_VERSION")))),
        );
    });
}
