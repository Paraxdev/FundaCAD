use super::*;

fn files(dir: &Path) -> Vec<(String, Option<String>)> {
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap())
        .map(|f| (f.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(f.path()).ok()))
        .collect();
    all.sort();
    all
}

fn model_and_library(path: &Path) -> Result<(), Failure> {
    std::fs::write(path, "new model")?;
    std::fs::write(path.with_extension("mtl"), "new library")?;
    Ok(())
}

#[test]
fn a_model_and_its_companion_are_replaced_together_or_not_at_all() {
    let file = |name: &str, text: &str| (name.to_owned(), Some(text.to_owned()));
    for blocked in [Some("a.mtl"), Some("a.obj"), None] {
        let dir = tempfile::tempdir().unwrap();
        for (name, old) in [("a.mtl", "old library"), ("a.obj", "old model")] {
            let at = dir.path().join(name);
            if blocked == Some(name) {
                std::fs::create_dir(at).unwrap();
            } else {
                std::fs::write(at, old).unwrap();
            }
        }
        let before = files(dir.path());
        let done = whole(&dir.path().join("a.obj"), model_and_library);
        assert_eq!(done.is_ok(), blocked.is_none());
        let after = [file("a.mtl", "new library"), file("a.obj", "new model")];
        assert_eq!(files(dir.path()), if blocked.is_none() { after.to_vec() } else { before }, "{blocked:?}");
    }
}
