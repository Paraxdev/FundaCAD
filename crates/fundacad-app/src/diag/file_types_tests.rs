use std::collections::BTreeMap;
use std::path::PathBuf;

use super::super::update_install::{Manual, Target};
use super::*;

const OURS: &str = "FundaCAD2Experimental.funda";
const V1: &str = "FundaCAD document";

#[derive(Default, Clone, Debug, PartialEq)]
struct Fake {
    user: BTreeMap<(String, String), String>,
    machine: BTreeMap<String, String>,
    classes: Vec<String>,
    locked: bool,
}

impl Fake {
    /// Ours is installed and `owner` holds `.funda`.
    fn owned_by(owner: Option<&str>, classes: &[&str]) -> Fake {
        let mut f = Fake { classes: classes.iter().map(|c| c.to_string()).collect(), ..Default::default() };
        if let Some(o) = owner {
            f.user.insert((".funda".into(), String::new()), o.into());
        }
        f
    }

    fn with_backup(mut self) -> Fake {
        self.user.insert((".funda".into(), format!("{OURS}_backup")), String::new());
        self
    }

    fn owner(&self) -> Option<&str> {
        self.user.get(&(".funda".to_string(), String::new())).map(String::as_str)
    }
}

impl Classes for Fake {
    fn user(&self, ext: &str, value: &str) -> Option<String> {
        self.user.get(&(ext.to_string(), value.to_string())).cloned()
    }

    fn machine(&self, ext: &str) -> Option<String> {
        self.machine.get(ext).cloned()
    }

    fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|c| c.eq_ignore_ascii_case(class))
    }

    fn set_owner(&mut self, ext: &str, class: &str) -> Result<(), String> {
        if self.locked {
            return Err("access denied".into());
        }
        self.user.insert((ext.into(), String::new()), class.into());
        Ok(())
    }
}

#[test]
fn an_extension_left_with_a_deleted_class_is_taken_back_once() {
    let mut f = Fake::owned_by(Some(V1), &[OURS]);
    assert_eq!(repair(&mut f), [".funda"]);
    assert_eq!(f, Fake::owned_by(Some(OURS), &[OURS]));
    assert!(repair(&mut f).is_empty());
}

#[test]
fn a_class_that_exists_keeps_its_files() {
    for mut f in [
        Fake::owned_by(Some(V1), &[OURS, V1]).with_backup(),
        Fake::owned_by(Some("fundacad DOCUMENT"), &[OURS, V1]),
        Fake::owned_by(Some(OURS), &[OURS]),
    ] {
        let before = f.clone();
        assert!(repair(&mut f).is_empty());
        assert_eq!(f, before);
    }
}

#[test]
fn a_cleared_owner_is_taken_back_only_when_this_app_had_the_files() {
    for owner in [None, Some("")] {
        let mut never = Fake::owned_by(owner, &[OURS]);
        assert!(repair(&mut never).is_empty());
        let mut had = Fake::owned_by(owner, &[OURS]).with_backup();
        assert_eq!(repair(&mut had), [".funda"]);
        assert_eq!(had.owner(), Some(OURS));
    }
}

#[test]
fn an_owner_for_the_whole_pc_counts_when_the_user_has_none() {
    let mut f = Fake::owned_by(None, &[OURS, V1]).with_backup();
    f.machine.insert(".funda".into(), V1.into());
    assert!(repair(&mut f).is_empty());
    f.classes.retain(|c| c != V1);
    assert_eq!(repair(&mut f), [".funda"]);
}

#[test]
fn both_shared_extensions_are_looked_at_and_a_class_of_ours_that_is_gone_is_never_named() {
    let mut f = Fake::owned_by(Some(V1), &[OURS, "FundaCAD2Experimental.fundab"]);
    f.user.insert((".fundab".into(), String::new()), "FundaCAD binary document".into());
    assert_eq!(repair(&mut f), [".funda", ".fundab"]);
    let mut gone = Fake::owned_by(Some(V1), &[]);
    assert!(repair(&mut gone).is_empty());
    assert_eq!(gone.owner(), Some(V1));
}

#[test]
fn a_refused_write_is_not_reported_as_taken() {
    let mut f = Fake { locked: true, ..Fake::owned_by(Some(V1), &[OURS]) };
    assert!(repair(&mut f).is_empty());
}

#[test]
fn only_a_release_copy_from_the_setup_looks() {
    let dir = PathBuf::from("C:/Apps/FundaCAD 2");
    let setup = Ok(Target::Setup { dir: dir.clone() });
    assert!(applies(&setup, false));
    assert!(!applies(&setup, true));
    assert!(!applies(&Ok(Target::Portable { exe: dir.join("fundacad.exe") }), false));
    assert!(!applies(&Err(Manual::Folder), false));
}

#[test]
fn the_classes_are_the_ones_the_installer_writes() {
    let nsi = include_str!("../../../../packaging/fc2/windows/installer.nsi");
    for (ext, class) in TYPES {
        let line = format!("ASSOCIATE_SHARED \"{}\" \"{class}\"", &ext[1..]);
        assert!(nsi.contains(&line), "{line}");
    }
    assert_eq!(nsi.matches("!insertmacro ASSOCIATE_SHARED ").count(), TYPES.len());
}
