use super::*;
use crate::import::{MAX_IMPORT_BREP_FILE_BYTES, MAX_IMPORT_FILE_BYTES};

#[test]
fn a_limit_not_passed_or_not_a_number_is_the_default() {
    let plain = Limits::read(|_| None);
    assert_eq!((plain.triangles, plain.faces, plain.file_bytes), (150_000, 60_000, MAX_IMPORT_FILE_BYTES));
    assert_eq!((plain.brep_bytes(), plain.directions()), (MAX_IMPORT_BREP_FILE_BYTES, 20_000));
    for bad in ["", "0", "-5", "lots", "1e6"] {
        assert_eq!(Limits::read(|_| Some(bad.into())), plain, "{bad:?}");
    }
}

#[test]
fn a_passed_limit_replaces_its_default_alone() {
    let raised = Limits::read(|name| (name == FILE_ENV).then(|| "512".into()));
    assert_eq!(raised.file_bytes, 2 * MAX_IMPORT_FILE_BYTES);
    assert_eq!(raised.brep_bytes(), 2 * MAX_IMPORT_BREP_FILE_BYTES);
    assert_eq!(raised.triangles, mesh::MAX_IMPORT_TRIANGLES);
}
