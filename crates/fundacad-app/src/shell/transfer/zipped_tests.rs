use std::io::Read;

use super::Zipped;

/// The names and bytes in the zip at `path`, in its order.
fn held(path: &str) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut held = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        held.push((file.name().unwrap().into_owned(), bytes));
    }
    held
}

#[test]
fn every_body_is_in_the_one_document_that_was_picked() {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-zipped", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The system made the document empty, and the person took its extension off.
    let picked = dir.join("Bracket");
    std::fs::write(&picked, "").unwrap();
    let mine = dir.join("parts");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join("lid.funda"), b"mine").unwrap();
    let other = Zipped::new(&dir.join("other.zip")).unwrap();
    let zipped = Zipped::new(&picked).unwrap();
    assert_ne!(other.path().parent(), zipped.path().parent());
    let bodies = zipped.path();
    assert_eq!(bodies.file_name().unwrap(), "Bracket");
    assert!(!bodies.exists() && bodies.parent().unwrap().is_dir(), "the engine makes the folder itself");
    std::fs::create_dir(&bodies).unwrap();
    let written = ["Lid.stl", "Größe.stl"].map(|n| bodies.join(n).to_string_lossy().into_owned());
    for (i, path) in written.iter().enumerate() {
        std::fs::write(path, vec![i as u8; 5000]).unwrap();
    }
    let packed = zipped.pack(&written).unwrap();
    assert_eq!(packed, dir.join("Bracket.zip").to_string_lossy());
    assert_eq!(held(&packed), [("Lid.stl".to_owned(), vec![0; 5000]), ("Größe.stl".to_owned(), vec![1; 5000])]);
    assert_eq!(std::fs::read(mine.join("lid.funda")).unwrap(), b"mine");
    assert!(!bodies.parent().unwrap().exists());
    assert!(other.path().parent().unwrap().is_dir());
    drop(other);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Writes the model at `obj` with its materials and a picture beside it, as the engine does, which names only the model.
fn with_materials(obj: &std::path::Path) -> [String; 3] {
    let stem = obj.file_stem().unwrap().to_string_lossy();
    let names = [format!("{stem}.obj"), format!("{stem}.mtl"), format!("{stem}_1.png")];
    std::fs::write(obj, format!("mtllib {}\n", names[1])).unwrap();
    std::fs::write(obj.with_file_name(&names[1]), format!("newmtl Oak\nmap_Kd {}\n", names[2])).unwrap();
    std::fs::write(obj.with_file_name(&names[2]), "a picture").unwrap();
    names
}

#[test]
fn an_obj_goes_into_the_zip_with_its_materials_and_pictures() {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-zipped-obj", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for each in [false, true] {
        let zipped = Zipped::new(&dir.join("Bracket.zip")).unwrap();
        let to = zipped.path();
        let models = if each {
            std::fs::create_dir(&to).unwrap();
            vec![to.join("Lid.obj"), to.join("Base.obj")]
        } else {
            vec![to.with_extension("obj")]
        };
        let mut want: Vec<String> = models.iter().flat_map(|m| with_materials(m)).collect();
        let written: Vec<String> = models.iter().map(|m| m.to_string_lossy().into_owned()).collect();
        let packed = zipped.pack(&written).unwrap();
        let held = held(&packed);
        let mut names: Vec<String> = held.iter().map(|f| f.0.clone()).collect();
        names.sort();
        want.sort();
        assert_eq!(names, want);
        assert!(held.iter().filter(|f| f.0.ends_with(".png")).all(|f| f.1 == b"a picture"));
        assert!(!to.parent().unwrap().exists());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
