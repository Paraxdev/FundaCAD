use std::sync::Arc;

use fundacad_client::Timing;

use super::*;

fn mesh(engine: bool) -> Mesh {
    let body = Body {
        id: "b1".into(),
        name: "Box".into(),
        positions: vec![0.0; 9],
        indices: vec![0, 1, 2],
        face_ids: vec![0],
        ..Body::default()
    };
    let ms = Duration::from_millis;
    Mesh {
        revision: 4,
        bodies: vec![Arc::new(body)],
        fresh: 1,
        timing: Timing {
            total: ms(30),
            first_byte: ms(12),
            transfer: ms(2),
            decode: ms(1),
            bytes: 2048,
            frames: 3,
            engine_build: engine.then(|| ms(8)),
            engine_mesh: engine.then(|| ms(3)),
            ..Timing::default()
        },
        ..Mesh::default()
    }
}

#[test]
fn the_stage_line_names_each_stage_and_the_engine_split() {
    let line = stages(&mesh(true), Duration::from_millis(5));
    assert_eq!(
        line,
        "build r4 delta: sent to first byte 12.0 ms (engine build 8.0 ms, mesh 3.0 ms), 2.0 KiB in 3 frames over \
         2.0 ms, decode 1.00 ms, scene 5.0 ms, 1 bodies (1 new), 1 triangles, total 30.0 ms"
    );
}

#[test]
fn an_engine_without_times_says_so() {
    assert!(stages(&mesh(false), Duration::ZERO).contains("(engine times not reported)"));
}

#[test]
fn a_body_line_has_its_triangles_and_bytes() {
    let m = mesh(true);
    assert_eq!(body_bytes(&m.bodies[0]), 4 * 13);
    assert_eq!(body_line(&m.bodies[0]), "body Box (b1): 1 triangles, 0.1 KiB");
    assert_eq!(gpu_text(Duration::from_micros(1500), 2, 4096), "gpu upload 1.5 ms for 2 bodies (4.0 KiB)");
}

#[test]
fn only_new_bodies_get_a_line_and_a_large_build_is_capped() {
    let m = mesh(true);
    assert_eq!(body_lines(&m, &m.bodies), Vec::<String>::new());
    assert_eq!(body_lines(&m, &[]).len(), 1);
    let many = Mesh {
        bodies: (0..BODY_LINES + 5).map(|i| Arc::new(Body { id: format!("b{i}"), ..Body::default() })).collect(),
        ..Mesh::default()
    };
    let lines = body_lines(&many, &many.bodies[..2]);
    assert_eq!(lines.len(), BODY_LINES + 1);
    assert_eq!(lines.last().unwrap(), "and 3 more new bodies");
}
