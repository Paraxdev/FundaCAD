use super::{path_for, Pack};
use crate::assets::Assets;
use gpui::AssetSource;

fn embedded(path: &str) -> bool {
    Assets.load(path).ok().flatten().is_some()
}

#[test]
fn a_stored_pack_is_read_as_fundacad_1_reads_it() {
    assert_eq!(Pack::parse(Some("anvil")), Pack::Anvil);
    assert_eq!(Pack::parse(Some("forge")), Pack::Forge);
    assert_eq!(Pack::parse(Some("Anvil")), Pack::Forge);
    assert_eq!(Pack::parse(Some("")), Pack::Forge);
    assert_eq!(Pack::parse(None), Pack::Forge);
}

#[test]
fn anvil_draws_its_own_icons_and_falls_back_to_forge() {
    assert_eq!(path_for("visible", Pack::Anvil, embedded), "icons/anvil/visible.svg");
    assert_eq!(path_for("extrude", Pack::Anvil, embedded), "icons/forge/extrude.svg");
    assert_eq!(path_for("visible", Pack::Forge, embedded), "icons/forge/visible.svg");
    assert_eq!(path_for("printing/print", Pack::Anvil, embedded), "icons/printing/print.svg");
    assert_eq!(path_for("visible", Pack::Anvil, |_| false), "icons/forge/visible.svg");
}

#[test]
fn every_anvil_icon_redraws_a_forge_one() {
    let anvil = Assets.list("icons/anvil/").unwrap();
    assert_eq!(anvil.len(), 14);
    for path in anvil {
        let forge = path.replace("icons/anvil/", "icons/forge/");
        assert!(embedded(&forge), "{path} has no forge icon to stand in for");
    }
}

#[gpui::test]
fn choosing_a_pack_redraws_the_icons_and_stores_it(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| super::set(Pack::Anvil, cx));
    assert_eq!(crate::ui::icon_path("visible"), "icons/anvil/visible.svg");
    assert_eq!(crate::settings::read::<String>(super::KEY).as_deref(), Some("anvil"));
    cx.update(|cx| super::set(Pack::Forge, cx));
    assert_eq!(crate::ui::icon_path("visible"), "icons/forge/visible.svg");
}
