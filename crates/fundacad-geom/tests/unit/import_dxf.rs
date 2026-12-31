use fundacad_geom::import::dxf::*;

fn dxf(insunits: i64, block: &str, entities: &str) -> Vec<u8> {
    let mut t = format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{insunits}\n0\nENDSEC\n");
    t += &format!(
        "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nB\n70\n0\n10\n0\n20\n0\n30\n0\n{block}0\nENDBLK\n0\nENDSEC\n"
    );
    t += &format!("0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n");
    t.into_bytes()
}

const UNIT_LINE: &str = "0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n1\n21\n0\n31\n0\n";
const UNIT_FACE: &str =
    "0\n3DFACE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n1\n21\n0\n31\n0\n12\n0\n22\n1\n32\n0\n13\n0\n23\n1\n33\n0\n";
const HUGE_ARRAY: &str = "0\nINSERT\n8\nL\n2\nB\n10\n0\n20\n0\n30\n0\n70\n30000\n71\n30000\n44\n2\n45\n2\n";

#[test]
fn a_huge_insert_array_stops_at_the_cap() {
    for block in [UNIT_LINE, UNIT_FACE] {
        let t = std::time::Instant::now();
        let err = read_dxf(&dxf(4, block, HUGE_ARRAY)).err().expect("a 30000 x 30000 array must be refused");
        assert!(err.contains("more than"), "{err}");
        assert!(t.elapsed().as_secs_f64() < 5.0, "took {:?}", t.elapsed());
    }
}

#[test]
fn layers_that_differ_only_in_case_are_one_sketch() {
    let walls = UNIT_LINE.replace("8\n0\n", "8\nWalls\n");
    let shouted = UNIT_LINE.replace("8\n0\n", "8\nWALLS\n").replace("21\n0", "21\n5");
    let ents = format!("{walls}{shouted}");
    let r = read_dxf(&dxf(4, "", &ents)).unwrap();
    let names: Vec<&str> = r.sketches.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["Walls"]);
    assert_eq!(r.sketches[0].1.len(), 2);
}

/// A turned ellipse squeezed by its block has axes of its own, found here by walking the squeezed curve.
#[test]
fn an_ellipse_in_a_squeezed_block_keeps_its_outline() {
    let block = "0\nELLIPSE\n8\n0\n10\n4\n20\n1\n30\n0\n11\n6\n21\n6\n31\n0\n40\n0.5\n41\n0\n42\n6.283185307179586\n";
    let insert = "0\nINSERT\n8\nL\n2\nB\n10\n100\n20\n50\n30\n0\n41\n1\n42\n3\n";
    let r = read_dxf(&dxf(4, block, insert)).unwrap();
    let e = &r.sketches[0].1[0];
    assert_eq!(e["type"], "ellipse", "{e}");
    let v = |k: &str| e[k].as_f64().unwrap();
    assert!((v("x") - 104.0).abs() < 1e-9 && (v("y") - 53.0).abs() < 1e-9, "{e}");
    let (s, c) = v("angle").to_radians().sin_cos();
    for k in 0..36 {
        let (sin, cos) = (f64::from(k) * 10.0).to_radians().sin_cos();
        let (x, y) = (6.0 * cos - 3.0 * sin, 3.0 * (6.0 * cos + 3.0 * sin));
        let (a, b) = ((x * c + y * s) / v("rx"), (y * c - x * s) / v("ry"));
        assert!((a.hypot(b) - 1.0).abs() < 1e-9, "{k}: {e}");
    }
}
