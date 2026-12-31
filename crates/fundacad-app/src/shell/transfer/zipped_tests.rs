use std::io::Read;

use super::Zipped;

#[test]
fn every_body_is_in_the_one_document_that_was_picked() {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-zipped", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The system made the document empty, and the person took its extension off.
    let picked = dir.join("Bracket");
    std::fs::write(&picked, "").unwrap();
    let zipped = Zipped::new(&picked).unwrap();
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
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&packed).unwrap()).unwrap();
    let mut held = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        held.push((file.name().unwrap().into_owned(), bytes));
    }
    assert_eq!(held, [("Lid.stl".to_owned(), vec![0; 5000]), ("Größe.stl".to_owned(), vec![1; 5000])]);
    assert!(!dir.join("parts").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
