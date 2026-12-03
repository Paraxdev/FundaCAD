use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::{dir_from, prune, read, touch, write, CAP, DIR_ENV, FLOOR};
use crate::shell::render_dock::previews::key::{file_name, RENDER_VERSION};

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-previews-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn key(n: u32) -> String {
    format!("{n:032x}")
}

fn age(path: &Path, secs: u64) {
    let when = SystemTime::now() - Duration::from_secs(secs);
    fs::OpenOptions::new().write(true).open(path).unwrap().set_modified(when).unwrap();
}

// Each preview is written `bytes` long, the first one oldest.
fn fill(dir: &Path, sizes: &[usize]) {
    for (i, &bytes) in sizes.iter().enumerate() {
        write(dir, &key(i as u32), &vec![i as u8; bytes]).unwrap();
        age(&dir.join(file_name(&key(i as u32))), 1000 - i as u64 * 10);
    }
}

fn names(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()
}

fn previews(ids: &[u32]) -> BTreeSet<String> {
    ids.iter().map(|&i| file_name(&key(i))).collect()
}

#[test]
fn a_missing_key_reads_as_none() {
    let dir = fresh("missing");
    assert_eq!(read(&dir, &key(7)), None);
    assert_eq!(read(&dir.join("not-made"), &key(7)), None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_write_reads_back_and_leaves_no_temp_file() {
    let dir = fresh("roundtrip").join("nested");
    let bytes: Vec<u8> = (0..=255u8).rev().chain(3..41).collect();
    write(&dir, &key(0x3a7f), &bytes).unwrap();
    assert_eq!(read(&dir, &key(0x3a7f)), Some(bytes));
    write(&dir, &key(0x3a7f), &[9, 8, 7]).unwrap();
    assert_eq!(read(&dir, &key(0x3a7f)), Some(vec![9, 8, 7]));
    assert_eq!(names(&dir), previews(&[0x3a7f]));
    fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn zero_one_or_many_previews_under_the_cap_all_stay() {
    for (n, sizes) in [vec![], vec![370], vec![120, 95, 233, 17, 141]].into_iter().enumerate() {
        let dir = fresh(&format!("under-{n}"));
        fill(&dir, &sizes);
        assert_eq!(prune(&dir, 1000, 600, RENDER_VERSION).unwrap(), 0);
        assert_eq!(names(&dir), previews(&(0..sizes.len() as u32).collect::<Vec<_>>()));
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn exactly_the_cap_stays_and_one_byte_over_prunes_to_the_floor() {
    let dir = fresh("boundary");
    fill(&dir, &[300, 250, 200, 250]);
    assert_eq!(prune(&dir, 1000, 600, RENDER_VERSION).unwrap(), 0);
    assert_eq!(names(&dir), previews(&[0, 1, 2, 3]));

    write(&dir, &key(4), &[1]).unwrap();
    assert_eq!(prune(&dir, 1000, 600, RENDER_VERSION).unwrap(), 2);
    assert_eq!(names(&dir), previews(&[2, 3, 4]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn other_versions_go_first_even_when_newer() {
    let dir = fresh("versions");
    fill(&dir, &[300, 200]);
    let old = format!("v{}-{}.jpg", RENDER_VERSION + 3, key(11));
    let older = format!("v{}-{}.jpg", RENDER_VERSION.wrapping_sub(1), key(12));
    fs::write(dir.join(&old), vec![5; 300]).unwrap();
    fs::write(dir.join(&older), vec![6; 250]).unwrap();
    fs::write(dir.join("notes.txt"), vec![7; 500]).unwrap();

    assert_eq!(prune(&dir, 1000, 600, RENDER_VERSION).unwrap(), 2);
    let mut want = previews(&[0, 1]);
    want.insert("notes.txt".into());
    assert_eq!(names(&dir), want);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn stale_temp_files_go_and_fresh_ones_stay() {
    let dir = fresh("tmp");
    fill(&dir, &[200, 300]);
    let stale = dir.join(format!("{}.41-2.tmp", file_name(&key(5))));
    let fresh_tmp = dir.join(format!("{}.41-3.tmp", file_name(&key(6))));
    fs::write(&stale, vec![1; 700]).unwrap();
    fs::write(&fresh_tmp, vec![2; 900]).unwrap();
    age(&stale, 2 * 60 * 60);
    age(&fresh_tmp, 59 * 60);

    assert_eq!(prune(&dir, 1000, 600, RENDER_VERSION).unwrap(), 1);
    let mut want = previews(&[0, 1]);
    want.insert(fresh_tmp.file_name().unwrap().to_string_lossy().into_owned());
    assert_eq!(names(&dir), want);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_oldest_go_first_and_a_touched_one_survives() {
    let dir = fresh("lru");
    fill(&dir, &[250, 250, 250, 250, 250]);
    touch(&dir, &key(0)).unwrap();

    assert_eq!(prune(&dir, 1000, 600, RENDER_VERSION).unwrap(), 3);
    assert_eq!(names(&dir), previews(&[0, 4]));
    assert!(touch(&dir, &key(1)).is_err());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pruning_one_folder_leaves_another_alone() {
    let first = fresh("leak-a");
    let second = fresh("leak-b");
    fill(&first, &[600, 500]);
    fill(&second, &[600, 500, 450]);
    write(&second, &key(0x77), &[3; 50]).unwrap();

    assert_eq!(prune(&first, 1000, 600, RENDER_VERSION).unwrap(), 1);
    assert_eq!(names(&first), previews(&[1]));
    assert_eq!(names(&second), previews(&[0, 1, 2, 0x77]));
    assert_eq!(read(&second, &key(0)), Some(vec![0; 600]));
    assert_eq!(read(&first, &key(0x77)), None);
    fs::remove_dir_all(&first).unwrap();
    fs::remove_dir_all(&second).unwrap();
}

#[test]
fn the_folder_override_wins_unless_empty() {
    let local = PathBuf::from("C:/Users/someone/AppData/Local");
    let over = PathBuf::from("D:/scratch/previews-run-3");
    assert_eq!(dir_from(Some(over.clone().into_os_string()), Some(local.clone())), Some(over));
    let real = local.join(crate::diag::logfile::APP_DIR).join("previews");
    assert_eq!(dir_from(Some(OsString::new()), Some(local.clone())), Some(real.clone()));
    assert_eq!(dir_from(None, Some(local)), Some(real));
    assert_eq!(dir_from(None, None), None);
    assert_eq!(DIR_ENV, "FUNDACAD_PREVIEW_DIR");
    assert_eq!(super::dir(), dir_from(std::env::var_os(DIR_ENV), dirs::data_local_dir()));
}

#[test]
fn the_cap_keeps_a_quarter_of_headroom() {
    assert_eq!((CAP, FLOOR), (8 * 1024 * 1024, 6 * 1024 * 1024));
}
