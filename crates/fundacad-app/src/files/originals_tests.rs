use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::{Failed, News, Originals, Place};

/// A cloud: what each uri holds, and why it refuses.
#[derive(Default)]
pub struct Cloud {
    pub holds: Mutex<HashMap<String, Vec<u8>>>,
    pub refuses: Mutex<Option<&'static str>>,
    pub reads: Mutex<u32>,
    pub writes: Mutex<u32>,
    released: Mutex<Vec<String>>,
    nameless: Mutex<bool>,
    /// The next this many writes stop half way, as in a cloud that is full.
    halves: Mutex<u32>,
}

impl Place for Arc<Cloud> {
    fn read(&self, uri: &str, to: &Path) -> Result<(), String> {
        *self.reads.lock().unwrap() += 1;
        let held = self.holds.lock().unwrap().get(uri).cloned().ok_or("it is gone")?;
        std::fs::write(to, held).map_err(|e| e.to_string())
    }
    fn write(&self, uri: &str, from: &Path) -> Result<(), String> {
        *self.writes.lock().unwrap() += 1;
        if let Some(why) = *self.refuses.lock().unwrap() {
            return Err(why.into());
        }
        let bytes = std::fs::read(from).unwrap();
        let mut halves = self.halves.lock().unwrap();
        if *halves > 0 {
            *halves -= 1;
            self.holds.lock().unwrap().insert(uri.into(), bytes[..bytes.len() / 2].into());
            return Err("it is full".into());
        }
        self.holds.lock().unwrap().insert(uri.into(), bytes);
        Ok(())
    }
    fn name(&self, uri: &str) -> Option<String> {
        (!*self.nameless.lock().unwrap()).then(|| uri.rsplit('/').next().unwrap().into())
    }
    fn watch(&self, _folder: &Path) {}
    fn release(&self, uri: &str) {
        self.released.lock().unwrap().push(uri.into());
    }
}

const URI: &str = "content://cloud/part.funda";

pub struct Phone {
    pub cloud: Arc<Cloud>,
    pub originals: Arc<Originals>,
    pub root: PathBuf,
    heard: Arc<Mutex<Vec<News>>>,
}

impl Phone {
    pub fn new(name: &str, original: &[u8]) -> Self {
        let root = std::env::temp_dir().join(format!("fundacad-app-test-{}-originals-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let cloud = Arc::new(Cloud::default());
        cloud.holds.lock().unwrap().insert(URI.into(), original.into());
        let heard = Arc::<Mutex<Vec<News>>>::default();
        let hear = heard.clone();
        let place = Box::new(cloud.clone());
        let originals = Arc::new(Originals::new(root.clone(), place, Box::new(move |n| hear.lock().unwrap().push(n))));
        Self { cloud, originals, root, heard }
    }

    /// The next start of the app.
    fn start(&self, used: &[PathBuf]) {
        Originals::new(self.root.clone(), Box::new(self.cloud.clone()), Box::new(|_| {})).resume(used);
    }

    pub fn pick(&self) -> PathBuf {
        self.originals.take("a1", URI).unwrap()
    }

    pub fn original(&self) -> Vec<u8> {
        self.cloud.holds.lock().unwrap()[URI].clone()
    }

    pub fn change(&self, to: &[u8]) {
        self.cloud.holds.lock().unwrap().insert(URI.into(), to.into());
    }

    pub fn refuse(&self, why: Option<&'static str>) {
        *self.cloud.refuses.lock().unwrap() = why;
    }

    pub fn heard(&self) -> Vec<News> {
        std::mem::take(&mut self.heard.lock().unwrap())
    }

    fn save(&self, path: &Path, text: &[u8]) -> Result<(), Failed> {
        self.originals.save(path, || std::fs::write(path, text).map_err(|e| e.to_string()))
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn text(path: &Path) -> String {
    String::from_utf8(std::fs::read(path).unwrap()).unwrap()
}

fn not_written(error: &str) -> Vec<News> {
    vec![News::NotWritten { name: "part.funda".into(), error: error.into() }]
}

#[test]
fn a_copy_without_changes_follows_its_original() {
    let phone = Phone::new("follows", b"one");
    let path = phone.pick();
    assert_eq!((text(&path).as_str(), path.file_name().unwrap().to_str()), ("one", Some("part.funda")));
    phone.change(b"two, from the PC");
    phone.originals.refresh(&path);
    assert_eq!(text(&path), "two, from the PC");
    assert_eq!(phone.save(&path, b"three"), Ok(()));
    assert_eq!(phone.original(), b"three");
    assert_eq!(phone.heard(), []);
    assert_eq!(std::fs::read_dir(&phone.root).unwrap().count(), 2, "the folder and its link");
}

#[test]
fn a_copy_keeps_its_name_when_the_place_does_not_say_it() {
    let phone = Phone::new("nameless", b"one");
    let path = phone.pick();
    *phone.cloud.nameless.lock().unwrap() = true;
    assert_eq!(phone.pick(), path);
    assert_eq!(text(&path), "one");
    assert!(phone.originals.take("b2", URI).unwrap().ends_with("b2/document"));
}

#[test]
fn a_change_on_both_sides_keeps_both() {
    let phone = Phone::new("both", b"one");
    let path = phone.pick();
    phone.refuse(Some("offline"));
    assert_eq!(phone.save(&path, b"mine"), Err(Failed::Deliver("offline".into())));
    phone.refuse(None);
    phone.change(b"theirs");
    phone.originals.refresh(&path);
    assert_eq!((text(&path).as_str(), phone.original()), ("theirs", b"theirs".to_vec()));
    let kept = phone.root.join("a1-2").join("part 2.funda");
    assert_eq!(text(&kept), "mine");
    assert_eq!(phone.heard(), [News::Kept { name: "part.funda".into(), path: kept.clone() }]);
    assert_eq!(phone.save(&kept, b"mine too"), Ok(()));
    assert_eq!(phone.original(), b"theirs", "the copy that was kept has no original");
}

#[test]
fn what_could_not_be_written_survives_a_new_pick_and_is_sent_later() {
    let phone = Phone::new("unsent", b"one");
    let path = phone.pick();
    phone.refuse(Some("read only"));
    assert_eq!(phone.save(&path, b"mine"), Err(Failed::Deliver("read only".into())));
    let tried = *phone.cloud.writes.lock().unwrap();
    phone.originals.written(&path);
    assert_eq!(*phone.cloud.writes.lock().unwrap(), tried, "the same is not tried twice for one save");
    assert_eq!(phone.pick(), path);
    assert_eq!((text(&path).as_str(), phone.heard()), ("mine", not_written("read only")));
    phone.originals.resume(&[]);
    assert_eq!((text(&path).as_str(), phone.heard()), ("mine", not_written("read only")));
    phone.refuse(None);
    phone.originals.resume(std::slice::from_ref(&path));
    assert_eq!((phone.original(), phone.heard()), (b"mine".to_vec(), vec![]));
    phone.cloud.holds.lock().unwrap().clear();
    phone.originals.refresh(&path);
    assert_eq!(phone.heard(), [News::Unreadable { name: "part.funda".into(), error: "it is gone".into() }]);
    assert_eq!(text(&path), "mine");
}

#[test]
fn a_write_the_end_of_the_app_cut_off_is_done_again() {
    let phone = Phone::new("cut", b"one");
    let path = phone.pick();
    phone.refuse(Some("killed"));
    let _ = phone.save(&path, b"mine, and long");
    phone.refuse(None);
    for left in [&b""[..], b"mine, a"] {
        phone.change(left);
        assert!(!phone.originals.changed(&path, None));
        phone.originals.refresh(&path);
        assert_eq!((phone.original(), phone.heard()), (b"mine, and long".to_vec(), vec![]));
        phone.refuse(Some("killed"));
        let _ = phone.save(&path, b"mine, and long");
        phone.refuse(None);
    }
}

#[test]
fn a_write_that_stops_half_way_gives_the_original_back_what_it_had() {
    let phone = Phone::new("half", b"one, from the PC");
    let path = phone.pick();
    *phone.cloud.halves.lock().unwrap() = 1;
    assert_eq!(phone.save(&path, b"mine, and long"), Err(Failed::Deliver("it is full".into())));
    assert_eq!(phone.original(), b"one, from the PC");
    assert_eq!(std::fs::read_dir(&phone.root).unwrap().count(), 2, "the folder and its link");
    assert!(!phone.originals.changed(&path, None));

    *phone.cloud.halves.lock().unwrap() = 2;
    assert_eq!(phone.save(&path, b"mine, and longer"), Err(Failed::Deliver("it is full".into())));
    assert_eq!(phone.original(), b"one, fro", "not even what it had fits any more");
    assert!(!phone.originals.changed(&path, None), "nobody else wrote that half");
    phone.originals.refresh(&path);
    assert_eq!((phone.original(), phone.heard()), (b"mine, and longer".to_vec(), vec![]));
    assert_eq!(std::fs::read_dir(&phone.root).unwrap().count(), 2);
}

#[test]
fn a_failed_replace_restores_the_latest_original_after_a_cut_off_save() {
    let phone = Phone::new("newer", b"one, from the PC");
    let path = phone.pick();
    *phone.cloud.halves.lock().unwrap() = 2;
    phone.save(&path, b"mine, and long").unwrap_err();
    phone.change(b"new work from the PC");
    assert!(phone.originals.changed(&path, None));
    *phone.cloud.halves.lock().unwrap() = 1;
    phone.save(&path, b"mine, and longer").unwrap_err();
    assert_eq!(phone.original(), b"new work from the PC");
}

#[test]
fn a_save_knows_that_the_original_changed_since_it_was_opened() {
    let phone = Phone::new("since", b"one");
    let path = phone.pick();
    let base = phone.originals.link("a1").unwrap().same;
    assert!(!phone.originals.changed(&path, base.as_deref()));
    phone.change(b"two");
    assert!(phone.originals.changed(&path, base.as_deref()));
    phone.pick();
    assert!(phone.originals.changed(&path, base.as_deref()), "a second pick does not change what is open");
    phone.cloud.holds.lock().unwrap().clear();
    assert!(!phone.originals.changed(&path, base.as_deref()), "an original that is gone is a failed write");
    assert!(!phone.originals.changed(Path::new("plain.funda"), None));
}

#[test]
fn an_export_goes_to_the_place_it_was_made_for() {
    let phone = Phone::new("export", b"");
    let bare = "content://cloud/lid";
    phone.cloud.holds.lock().unwrap().insert(bare.into(), Vec::new());
    let path = phone.originals.take("b2", bare).unwrap();
    let step = path.with_file_name("lid.step");
    std::fs::write(path.with_file_name("lid.step.tmp-1"), b"half").unwrap();
    std::fs::write(path.with_file_name("other.step"), b"other").unwrap();
    std::fs::write(&step, b"solid").unwrap();
    for name in ["lid.step.tmp-1", "other.step", "lid.step"] {
        phone.originals.written(&path.with_file_name(name));
    }
    assert_eq!(phone.cloud.holds.lock().unwrap()[bare], b"solid");
    assert_eq!(*phone.cloud.writes.lock().unwrap(), 1);
    assert_eq!(phone.originals.take("b2", bare).unwrap(), step, "the extension the app added stays");
}

#[test]
fn a_start_drops_only_copies_that_nothing_needs() {
    let phone = Phone::new("prune", b"one");
    let mesh = "content://cloud/lid.STL";
    phone.cloud.holds.lock().unwrap().insert(mesh.into(), b"one".into());
    let path = phone.originals.take("b2", mesh).unwrap();
    phone.start(std::slice::from_ref(&path));
    assert!(path.is_file(), "it is in the recent list");
    phone.originals.resume(&[]);
    assert!(path.is_file(), "it was picked before the start was through");
    phone.refuse(Some("offline"));
    let _ = phone.save(&path, b"mine");
    phone.start(&[]);
    assert!(path.is_file(), "nobody else has it");
    phone.refuse(None);
    phone.start(&[]);
    assert_eq!(phone.cloud.holds.lock().unwrap()[mesh], b"mine");
    assert_eq!(std::fs::read_dir(&phone.root).unwrap().count(), 0);
    assert_eq!(*phone.cloud.released.lock().unwrap(), [mesh]);
}

#[test]
fn a_start_keeps_what_a_document_can_name_by_its_path() {
    let phone = Phone::new("named", b"a linked part");
    let picture = "content://cloud/bumps.png";
    phone.cloud.holds.lock().unwrap().insert(picture.into(), b"pixels".into());
    let kept = [phone.pick(), phone.originals.take("b2", picture).unwrap()];
    phone.start(&[]);
    assert_eq!(kept.map(|p| text(&p)), ["a linked part", "pixels"]);
}

#[test]
fn a_document_of_an_older_app_is_compared_before_anything_is_written_over() {
    let phone = Phone::new("older", b"theirs");
    let path = phone.root.join("a1").join("part.funda");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"mine").unwrap();
    phone.originals.adopt(vec![["a1", "part.funda", URI].map(String::from)]);
    phone.originals.resume(&[]);
    assert_eq!(text(&path), "mine", "which one is newer is not known yet");
    phone.originals.refresh(&path);
    assert_eq!(text(&path), "theirs");
    assert!(matches!(&phone.heard()[..], [News::Kept { path, .. }] if text(path) == "mine"));
}
