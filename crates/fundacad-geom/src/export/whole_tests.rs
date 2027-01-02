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
fn a_model_and_its_companion_are_published_together_or_not_at_all() {
    let file = |name: &str, text: &str| (name.to_owned(), Some(text.to_owned()));
    for blocked in [Some("a.mtl"), Some("a.obj"), None] {
        let dir = tempfile::tempdir().unwrap();
        for (name, old) in [("a.mtl", "old library"), ("a.obj", "old model")] {
            let at = dir.path().join(name);
            if blocked == Some(name) {
                std::fs::create_dir(at).unwrap();
            } else if name == "a.obj" {
                std::fs::write(at, old).unwrap();
            }
        }
        let before = files(dir.path());
        let done = whole(&dir.path().join("a.obj"), model_and_library);
        assert_eq!(done.is_ok(), blocked.is_none());
        let after = [file("a.mtl", "new library"), file("a.obj", "new model")];
        assert_eq!(files(dir.path()), if blocked.is_none() { after.to_vec() } else { before }, "{blocked:?}");
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.obj");
    std::fs::write(&path, "old model").unwrap();
    std::fs::write(path.with_extension("mtl"), "another library").unwrap();
    let before = files(dir.path());
    assert!(whole(&path, model_and_library).is_err());
    assert_eq!(files(dir.path()), before);
}

#[test]
fn a_cancel_keeps_the_old_file_and_is_too_late_once_the_new_one_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.obj");
    std::fs::write(&path, "old model").unwrap();
    let token = fundacad_protocol::CancelToken::new();
    {
        let _cancel = crate::cancel::install(Some(token.clone()));
        let stopped = whole(&path, |staged| {
            token.cancel();
            model_and_library(staged)
        });
        assert!(stopped.is_err());
    }
    assert_eq!(files(dir.path()), [("a.obj".to_owned(), Some("old model".to_owned()))]);

    let token = fundacad_protocol::CancelToken::new();
    let _cancel = crate::cancel::install(Some(token.clone()));
    assert!(whole(&path, model_and_library).is_ok());
    token.cancel();
    assert!(!token.is_cancelled(), "the export is not reported as cancelled with its file replaced");
}

#[test]
fn a_cancelled_export_of_separate_bodies_leaves_no_folder_in_the_way_of_the_next() {
    let doc = json!({"features": [
        {"id": "a", "type": "box", "length": 31, "width": 17, "height": 9},
        {"id": "b", "type": "cylinder", "radius": 4, "height": 23},
        {"id": "m", "type": "move", "x": 37.5},
    ]});
    let built = builder::rebuild(&CadDocument::from_value_lenient(&doc).unwrap(), &doc, &builder::NoWatch);
    let Ok(built) = built else { panic!("it builds") };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("parts.step");
    let req = Map::from_iter([("separate".to_owned(), json!(true))]);
    let export = || export_built(&req, &doc, "step", &path.to_string_lossy(), &built.bodies, &[]);
    let token = fundacad_protocol::CancelToken::new();
    token.cancel();
    {
        let _cancel = crate::cancel::install(Some(token));
        assert!(export().contains_key("error"));
    }
    assert!(files(dir.path()).is_empty());
    let paths = export()["paths"].as_array().unwrap().clone();
    assert!(paths.len() == 2 && paths.iter().all(|p| Path::new(p.as_str().unwrap()).is_file()), "{paths:?}");
    assert_eq!(files(dir.path()).len(), 1);
    let folder = dir.path().join("parts");
    let before = files(&folder);
    assert!(export().contains_key("error"));
    assert_eq!(files(&folder), before);
}
