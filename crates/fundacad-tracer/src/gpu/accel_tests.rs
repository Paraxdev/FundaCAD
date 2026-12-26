use super::blas_vertices;

#[test]
fn the_vertex_after_the_last_one_is_there_for_a_driver_that_reads_it() {
    let v = blas_vertices(&[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    assert_eq!(v, [1.0, 2.0, 3.0, 0.0, 4.0, 5.0, 6.0, 0.0, 4.0, 5.0, 6.0, 0.0]);
    assert!(blas_vertices(&[]).is_empty());
}
