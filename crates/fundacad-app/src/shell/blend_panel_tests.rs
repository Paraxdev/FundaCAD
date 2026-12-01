use super::row_labels;

#[test]
fn edges_are_numbered_over_the_resolved_ones_and_the_rest_are_marked_unresolved() {
    assert_eq!(row_labels(&[true, true, false, true]), ["Edge 1", "Edge 2", "Unresolved edge", "Edge 3"]);
    assert!(row_labels(&[]).is_empty());
}
