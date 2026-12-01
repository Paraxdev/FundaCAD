//! FundaCAD 1's navigation.ts: the button presets and the radial menu's mouse trigger added to them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Right,
    MiddleShift,
    MiddleCtrl,
    AltLeft,
}

impl Preset {
    pub const ALL: [Preset; 4] = [Preset::Right, Preset::MiddleShift, Preset::MiddleCtrl, Preset::AltLeft];

    pub fn id(self) -> &'static str {
        match self {
            Preset::Right => "right",
            Preset::MiddleShift => "middle-shift",
            Preset::MiddleCtrl => "middle-ctrl",
            Preset::AltLeft => "alt-left",
        }
    }

    /// The catalog key of its label.
    pub fn label(self) -> &'static str {
        match self {
            Preset::Right => "navigation.preset.right",
            Preset::MiddleShift => "navigation.preset.middleShift",
            Preset::MiddleCtrl => "navigation.preset.middleCtrl",
            Preset::AltLeft => "navigation.preset.altLeft",
        }
    }

    pub fn parse(v: Option<&str>) -> Preset {
        Self::ALL.into_iter().find(|p| Some(p.id()) == v).unwrap_or(Preset::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    fn id(self) -> &'static str {
        match self {
            Button::Left => "left",
            Button::Right => "right",
            Button::Middle => "middle",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Orbit,
    Pan,
    Zoom,
    /// The radial menu's mouse trigger.
    Gesture,
}

impl Does {
    fn id(self) -> &'static str {
        match self {
            Does::Orbit => "orbit",
            Does::Pan => "pan",
            Does::Zoom => "zoom",
            Does::Gesture => "other",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// A row of the table. A modifier left None matches either way, and the first row that matches wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bind {
    pub button: Button,
    pub shift: Option<bool>,
    pub ctrl: Option<bool>,
    pub alt: Option<bool>,
    pub drag: Option<Does>,
}

const fn bind(button: Button, shift: Option<bool>, ctrl: Option<bool>, alt: Option<bool>, drag: Option<Does>) -> Bind {
    Bind { button, shift, ctrl, alt, drag }
}

const Y: Option<bool> = Some(true);
const N: Option<bool> = None;

pub fn table(p: Preset) -> Vec<Bind> {
    use Button::*;
    use Does::*;
    match p {
        Preset::Right => {
            vec![bind(Right, Y, N, N, Some(Pan)), bind(Right, N, N, N, Some(Orbit)), bind(Middle, N, N, N, Some(Pan))]
        }
        Preset::MiddleShift => vec![
            bind(Middle, Y, N, N, Some(Pan)),
            bind(Middle, N, Y, N, Some(Zoom)),
            bind(Middle, N, N, N, Some(Orbit)),
            bind(Right, N, N, N, None),
        ],
        Preset::MiddleCtrl => vec![
            bind(Middle, N, Y, N, Some(Pan)),
            bind(Middle, Y, N, N, Some(Zoom)),
            bind(Middle, N, N, N, Some(Orbit)),
            bind(Right, N, N, N, None),
        ],
        Preset::AltLeft => vec![
            bind(Left, Y, N, Y, Some(Pan)),
            bind(Left, N, Y, Y, Some(Zoom)),
            bind(Left, N, N, Y, Some(Orbit)),
            bind(Right, Y, N, N, Some(Pan)),
            bind(Right, N, N, N, Some(Orbit)),
            bind(Middle, N, N, N, Some(Pan)),
        ],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadialDrag {
    AltRight,
    Right,
    Middle,
    None,
}

impl RadialDrag {
    pub const ALL: [RadialDrag; 4] = [RadialDrag::AltRight, RadialDrag::Right, RadialDrag::Middle, RadialDrag::None];

    pub fn id(self) -> &'static str {
        match self {
            RadialDrag::AltRight => "alt-right",
            RadialDrag::Right => "right",
            RadialDrag::Middle => "middle",
            RadialDrag::None => "none",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RadialDrag::AltRight => "navigation.drag.altRight",
            RadialDrag::Right => "navigation.drag.right",
            RadialDrag::Middle => "navigation.drag.middle",
            RadialDrag::None => "navigation.drag.none",
        }
    }

    pub fn parse(v: Option<&str>) -> RadialDrag {
        Self::ALL.into_iter().find(|d| Some(d.id()) == v).unwrap_or(RadialDrag::AltRight)
    }
}

/// Why the trigger could not go in: the button's plain drag already does something in this preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub button: &'static str,
    pub action: &'static str,
}

/// FundaCAD 1's tableFor: the preset's table with the radial trigger added while the radial menu is on.
pub fn table_for(p: Preset, radial: bool, drag: RadialDrag) -> (Vec<Bind>, Option<Taken>) {
    let mut t = table(p);
    let button = match (radial, drag) {
        (false, _) | (_, RadialDrag::None) => return (t, None),
        (_, RadialDrag::AltRight) => {
            t.insert(0, bind(Button::Right, N, N, Y, Some(Does::Gesture)));
            return (t, None);
        }
        (_, RadialDrag::Right) => Button::Right,
        (_, RadialDrag::Middle) => Button::Middle,
    };
    let plain = t.iter_mut().find(|b| b.button == button && b.shift.is_none() && b.ctrl.is_none() && b.alt.is_none());
    match plain {
        Some(b) if b.drag.is_some() => {
            let action = b.drag.map_or("other", Does::id);
            (t, Some(Taken { button: button.id(), action }))
        }
        Some(b) => {
            b.drag = Some(Does::Gesture);
            (t, None)
        }
        None => {
            t.push(bind(button, N, N, N, Some(Does::Gesture)));
            (t, None)
        }
    }
}

fn fits(want: Option<bool>, held: bool) -> bool {
    want.is_none_or(|w| w == held)
}

/// What a press of `button` with `mods` does, None for a plain press (select on the left, the menu on the right).
pub fn lookup(table: &[Bind], button: Button, mods: Mods) -> Option<Does> {
    table
        .iter()
        .find(|b| b.button == button && fits(b.shift, mods.shift) && fits(b.ctrl, mods.ctrl) && fits(b.alt, mods.alt))
        .and_then(|b| b.drag)
}
