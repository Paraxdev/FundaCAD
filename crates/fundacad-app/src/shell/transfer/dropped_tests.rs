use super::dropped::{home_import, HomeImport};

#[test]
fn imports_over_home_ask_where_they_go_unless_the_document_is_blank() {
    assert_eq!(home_import(true, false, 2, false), HomeImport::Ask);
    assert_eq!(home_import(true, false, 2, true), HomeImport::Here, "the blank first document takes them");
}

#[test]
fn a_drop_that_opens_a_document_or_lands_beside_home_never_asks() {
    assert_eq!(home_import(true, true, 1, false), HomeImport::Here, "the imports go into the document just opened");
    assert_eq!(home_import(false, false, 3, false), HomeImport::Here);
    assert_eq!(home_import(true, false, 0, false), HomeImport::Here, "a panorama alone is not a part");
}
