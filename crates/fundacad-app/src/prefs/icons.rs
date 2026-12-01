//! FundaCAD 1's icon packs: forge, the outline set every icon has, and anvil, which redraws some of them solid.

#[cfg(test)]
#[path = "icons_tests.rs"]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;

use crate::settings;

/// FundaCAD 1's `fundacad.iconPack`.
pub const KEY: &str = "iconPack";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pack {
    #[default]
    Forge,
    Anvil,
}

impl Pack {
    pub const ALL: [Pack; 2] = [Pack::Forge, Pack::Anvil];

    pub fn id(self) -> &'static str {
        match self {
            Pack::Forge => "forge",
            Pack::Anvil => "anvil",
        }
    }

    /// An unknown id is forge, as FundaCAD 1 reads it.
    pub fn parse(v: Option<&str>) -> Pack {
        Self::ALL.into_iter().find(|p| Some(p.id()) == v).unwrap_or_default()
    }
}

/// A bare name is the pack's own drawing when it ships one, else forge's; `pack/name` is one a plugin ships.
pub fn path_for(name: &str, pack: Pack, has: impl Fn(&str) -> bool) -> String {
    if name.contains('/') {
        return format!("icons/{name}.svg");
    }
    if pack != Pack::Forge {
        let own = format!("icons/{}/{name}.svg", pack.id());
        if has(&own) {
            return own;
        }
    }
    format!("icons/forge/{name}.svg")
}

static ANVIL: AtomicBool = AtomicBool::new(false);

pub fn current() -> Pack {
    if ANVIL.load(Ordering::Relaxed) {
        Pack::Anvil
    } else {
        Pack::Forge
    }
}

/// Puts the stored pack on every icon, at startup.
pub fn apply_stored() {
    let pack = Pack::parse(settings::read::<String>(KEY).as_deref());
    ANVIL.store(pack == Pack::Anvil, Ordering::Relaxed);
}

pub fn set(pack: Pack, cx: &mut App) {
    ANVIL.store(pack == Pack::Anvil, Ordering::Relaxed);
    settings::write(KEY, &pack.id());
    cx.refresh_windows();
}
