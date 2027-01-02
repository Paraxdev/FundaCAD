use bytemuck::Zeroable;
use glam::{Mat4, Vec3};

use super::{
    body_cap, bounce_key, cap_quad, caster_key, face_draws, face_runs, face_slots, hatch, pack_body_uniform, rough_key,
    straddles, stretched, BodyUniforms, Overlay, Uniforms,
};

#[test]
fn body_uniforms_are_packed_into_their_aligned_buffer_slots() {
    let size = std::mem::size_of::<BodyUniforms>();
    let stride = size.next_multiple_of(256);
    let mut bytes = vec![0; stride * 2];
    let mut first = BodyUniforms::zeroed();
    first.offset = [1.0, 2.0, 3.0, 4.0];
    let mut second = BodyUniforms::zeroed();
    second.offset = [5.0, 6.0, 7.0, 8.0];

    pack_body_uniform(&mut bytes, stride, 0, &first);
    pack_body_uniform(&mut bytes, stride, 1, &second);

    assert_eq!(&bytes[..size], bytemuck::bytes_of(&first));
    assert_eq!(&bytes[stride..stride + size], bytemuck::bytes_of(&second));
    assert!(bytes[size..stride].iter().all(|b| *b == 0));
}

#[test]
fn the_cap_sits_on_the_plane_and_covers_the_box() {
    let (min, max) = (Vec3::new(-1.0, -2.0, 0.0), Vec3::new(3.0, 2.0, 10.0));
    let q = cap_quad([0.0, 0.0, 2.0, 8.0], min, max);
    assert_eq!(&q[..3], &[1.0, 0.0, 4.0]);
    let corner = Vec3::new(3.0, 2.0, 4.0) - Vec3::new(q[0], q[1], q[2]);
    assert!(q[3] > corner.x.abs().max(corner.y.abs()));
}

#[test]
fn a_plane_off_the_box_still_reaches_over_it() {
    let q = cap_quad([1.0, 0.0, 0.0, 50.0], Vec3::ZERO, Vec3::ONE);
    assert_eq!(&q[..3], &[50.0, 0.5, 0.5]);
    assert!(q[3] > 49.5);
}

#[test]
fn no_plane_or_no_bodies_means_no_cap() {
    assert_eq!(cap_quad([0.0; 4], Vec3::ZERO, Vec3::ONE)[3], 0.0);
    assert_eq!(cap_quad([0.0, 0.0, 1.0, 0.0], Vec3::INFINITY, Vec3::NEG_INFINITY)[3], 0.0);
}

#[test]
fn the_hatch_scales_with_the_window() {
    assert_eq!(&hatch(1.0)[..2], &[9.0, 2.0]);
    assert_eq!(&hatch(2.0)[..2], &[18.0, 4.0]);
    assert_eq!(&hatch(0.0)[..2], &[9.0, 2.0]);
}

#[test]
fn only_a_box_the_plane_runs_through_or_touches_straddles_it() {
    let (min, max) = (Vec3::ZERO, Vec3::ONE);
    assert!(straddles([1.0, 0.0, 0.0, 0.5], min, max));
    assert!(straddles([0.0, 0.0, 1.0, 1.0], min, max));
    assert!(!straddles([0.0, 0.0, 1.0, 2.0], min, max));
    assert!(!straddles([0.0, 0.0, -1.0, 0.5], Vec3::new(0.0, 0.0, 3.0), Vec3::new(1.0, 1.0, 4.0)));
    assert!(straddles([0.0, 0.6, 0.8, 1.0], min, max));
    assert!(!straddles([0.0; 4], min, max));
    assert!(!straddles([1.0, 0.0, 0.0, 0.0], Vec3::INFINITY, Vec3::NEG_INFINITY));
}

#[test]
fn each_body_gets_a_cap_of_its_own_size_or_none() {
    let clip = Some([0.0, 0.0, 1.0, 5.0]);
    let small = body_cap(clip, (Vec3::ZERO, Vec3::splat(10.0)));
    let big = body_cap(clip, (Vec3::splat(-50.0), Vec3::splat(50.0)));
    assert_eq!(&small[..3], &[5.0, 5.0, 5.0]);
    assert!(small[3] > 0.0 && small[3] < big[3]);
    assert_eq!(body_cap(clip, (Vec3::splat(20.0), Vec3::splat(30.0)))[3], 0.0);
    assert_eq!(body_cap(None, (Vec3::ZERO, Vec3::ONE))[3], 0.0);
}

#[test]
fn a_stretch_widens_the_box_the_way_it_moves() {
    let b = stretched((Vec3::ZERO, Vec3::ONE), Vec3::new(0.0, 0.0, 6.0));
    assert_eq!(b, (Vec3::ZERO, Vec3::new(1.0, 1.0, 7.0)));
    assert!(body_cap(Some([0.0, 0.0, 1.0, 5.0]), b)[3] > 0.0);
    let b = stretched((Vec3::ZERO, Vec3::ONE), Vec3::new(-2.0, 0.0, 0.0));
    assert_eq!(b, (Vec3::new(-2.0, 0.0, 0.0), Vec3::ONE));
}

#[test]
fn the_viewport_shader_validates() {
    use gpui_wgpu::wgpu::naga;
    let module = naga::front::wgsl::parse_str(&super::viewport_source()).expect("shader.wgsl parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("shader.wgsl validates");
}

#[test]
fn the_uniforms_match_the_shader_field_for_field() {
    use gpui_wgpu::wgpu::naga;
    use std::mem::offset_of;
    let module = naga::front::wgsl::parse_str(&super::viewport_source()).expect("shader.wgsl parses");
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
            (Some(n), naga::TypeInner::Struct { members, span }) if n == "Uniforms" => Some((members.clone(), *span)),
            _ => None,
        })
        .expect("shader.wgsl has Uniforms");
    let rust = [
        ("view_proj", offset_of!(Uniforms, view_proj)),
        ("eye", offset_of!(Uniforms, eye)),
        ("encode_srgb", offset_of!(Uniforms, encode_srgb)),
        ("clip", offset_of!(Uniforms, clip)),
        ("shade", offset_of!(Uniforms, shade)),
        ("hatch", offset_of!(Uniforms, hatch)),
        ("view_up", offset_of!(Uniforms, view_up)),
        ("look", offset_of!(Uniforms, look)),
        ("edge", offset_of!(Uniforms, edge)),
        ("grid", offset_of!(Uniforms, grid)),
        ("grid_cell", offset_of!(Uniforms, grid) + 16),
        ("grid_minor", offset_of!(Uniforms, grid_minor)),
        ("grid_major", offset_of!(Uniforms, grid_major)),
        ("edge_faint", offset_of!(Uniforms, edge_faint)),
        ("line", offset_of!(Uniforms, line)),
        ("light", offset_of!(Uniforms, light)),
        ("hover_colour", offset_of!(Uniforms, hover_colour)),
        ("select_colour", offset_of!(Uniforms, select_colour)),
        ("glow", offset_of!(Uniforms, glow)),
        ("view_axis", offset_of!(Uniforms, view_axis)),
        ("print", offset_of!(Uniforms, print)),
    ];
    let wgsl: Vec<_> = members.iter().map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize)).collect();
    let rust: Vec<_> = rust.iter().map(|(n, o)| (n.to_string(), *o)).collect();
    assert_eq!(wgsl, rust);
    assert_eq!(span as usize, std::mem::size_of::<Uniforms>());
}

#[test]
fn see_through_bodies_draw_farthest_first() {
    use super::back_to_front;
    let eye = Vec3::new(0.0, -100.0, 0.0);
    let view_proj =
        glam::Mat4::perspective_rh(0.8, 1.5, 1.0, 1000.0) * glam::Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Z);
    let at = |y: f32| (Vec3::new(-1.0, y - 1.0, -1.0), Vec3::new(1.0, y + 1.0, 1.0));
    assert_eq!(back_to_front(view_proj, &[at(0.0), at(40.0), at(-50.0)]), vec![1, 0, 2]);
    assert_eq!(back_to_front(view_proj, &[at(-50.0), at(-50.0)]), vec![0, 1]);
    assert!(back_to_front(view_proj, &[]).is_empty());
}

#[test]
fn the_body_uniforms_match_the_shader_field_for_field() {
    use gpui_wgpu::wgpu::naga;
    use std::mem::offset_of;
    let source = crate::viewport::renderer::studio_source();
    let module = naga::front::wgsl::parse_str(&source).expect("parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("validates");
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
            (Some(n), naga::TypeInner::Struct { members, span }) if n == "Body" => Some((members.clone(), *span)),
            _ => None,
        })
        .expect("shader.wgsl has Body");
    let rust = [
        ("offset", offset_of!(BodyUniforms, offset)),
        ("hover", offset_of!(BodyUniforms, hover)),
        ("fade", offset_of!(BodyUniforms, fade)),
        ("cap", offset_of!(BodyUniforms, cap)),
        ("selected", offset_of!(BodyUniforms, selected)),
        ("glow", offset_of!(BodyUniforms, glow)),
        ("paint", offset_of!(BodyUniforms, paint)),
        ("finish", offset_of!(BodyUniforms, finish)),
        ("optics", offset_of!(BodyUniforms, optics)),
        ("scatter", offset_of!(BodyUniforms, scatter)),
        ("absorb", offset_of!(BodyUniforms, absorb)),
        ("film", offset_of!(BodyUniforms, film)),
        ("sheen", offset_of!(BodyUniforms, sheen)),
        ("gloss", offset_of!(BodyUniforms, gloss)),
        ("dye", offset_of!(BodyUniforms, dye)),
        ("lobes", offset_of!(BodyUniforms, lobes)),
        ("place", offset_of!(BodyUniforms, place)),
        ("graph", offset_of!(BodyUniforms, graph)),
        ("wear", offset_of!(BodyUniforms, wear)),
        ("draft", offset_of!(BodyUniforms, draft)),
    ];
    let wgsl: Vec<_> = members.iter().map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize)).collect();
    assert_eq!(wgsl, rust.map(|(n, o)| (n.to_string(), o)).to_vec());
    assert_eq!(span as usize, std::mem::size_of::<BodyUniforms>());
}

#[test]
fn the_overlay_reads_unseen_bodies_from_the_flags() {
    use crate::viewport::lights::Flags;
    let o = Overlay {
        flags: vec![
            Flags::default(),
            Flags { cast_shadow: false, ..Flags::default() },
            Flags { camera: false, ..Flags::default() },
        ],
        ..Default::default()
    };
    assert!(o.unseen(2) && !o.unseen(0) && !o.unseen(9));
}

#[test]
fn the_shadow_bake_key_follows_each_face_and_every_body() {
    let at = [0; 3];
    let solid = [(0, 0, 30, false, at), (0, 30, 6, false, at)];
    assert_eq!(caster_key(solid), caster_key(solid));
    assert_ne!(caster_key(solid), caster_key([(0, 0, 30, false, at), (0, 30, 6, true, at)]));
    assert_ne!(caster_key([(64, 0, 6, false, at)]), caster_key([(65, 0, 6, false, at)]));
    assert_ne!(caster_key([(70, 0, 6, false, at)]), caster_key([(70, 0, 6, false, at), (71, 0, 6, false, at)]));
    assert_ne!(caster_key([(70, 0, 6, false, at)]), caster_key([(70, 0, 6, false, [0, 0, 1])]), "shown apart");
}

#[test]
fn the_studio_turns_only_the_solid_bodies_round() {
    use super::{draw_list, last_wins, Draw};
    let mut list = draw_list(&[2, 0, 1, 3], &[2, 0, 1, 3], |i| i != 3, |i| i == 3 || i == 0);
    let glass = list[3..].to_vec();
    last_wins(&mut list);
    assert_eq!(list[..3], [(1, Draw::Shaded), (0, Draw::Shaded), (2, Draw::Shaded)]);
    assert_eq!(list[3..], glass);
}

#[test]
fn each_see_through_body_tints_then_lights_after_the_opaque_ones() {
    use super::{draw_list, Draw};
    let list = |order: &[usize], set: &[usize]| draw_list(order, order, |i| !set.contains(&i), |i| set.contains(&i));
    assert!(list(&[], &[]).is_empty());
    assert_eq!(list(&[2, 0, 1], &[]), vec![(2, Draw::Shaded), (0, Draw::Shaded), (1, Draw::Shaded)]);
    assert_eq!(
        list(&[1, 3, 0], &[3]),
        vec![(1, Draw::Shaded), (0, Draw::Shaded), (3, Draw::GlassTint), (3, Draw::GlassLight)]
    );
    assert_eq!(
        list(&[4, 1, 0, 2, 3], &[4, 2, 3]),
        vec![
            (1, Draw::Shaded),
            (0, Draw::Shaded),
            (4, Draw::GlassTint),
            (4, Draw::GlassLight),
            (2, Draw::GlassTint),
            (2, Draw::GlassLight),
            (3, Draw::GlassTint),
            (3, Draw::GlassLight),
        ]
    );
    assert_eq!(
        list(&[5, 6], &[5, 6]),
        vec![(5, Draw::GlassTint), (5, Draw::GlassLight), (6, Draw::GlassTint), (6, Draw::GlassLight)]
    );
    assert_eq!(
        draw_list(&[0, 1], &[0, 1], |_| true, |i| i == 1),
        vec![(0, Draw::Shaded), (1, Draw::Shaded), (1, Draw::GlassTint), (1, Draw::GlassLight)],
        "a body with a glass face draws its solid faces first and the glass ones with the see through bodies"
    );
    assert_eq!(
        draw_list(&[0, 1, 2], &[2, 1, 0], |i| i != 2, |i| i != 1),
        vec![
            (0, Draw::Shaded),
            (1, Draw::Shaded),
            (2, Draw::GlassTint),
            (2, Draw::GlassLight),
            (0, Draw::GlassTint),
            (0, Draw::GlassLight),
        ],
        "only the see through bodies are sorted"
    );
}

#[test]
fn a_carried_box_holds_every_carried_corner() {
    use super::placed;
    let m = glam::Mat4::from_rotation_translation(
        glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        Vec3::new(14.0, -6.5, 3.25),
    );
    let b = (Vec3::new(-2.0, 1.0, 0.5), Vec3::new(6.0, 4.0, 9.0));
    let (lo, hi) = placed(b, m);
    assert!(lo.distance(Vec3::new(10.0, -8.5, 3.75)) < 1e-4, "{lo}");
    assert!(hi.distance(Vec3::new(13.0, -0.5, 12.25)) < 1e-4, "{hi}");
    let empty = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    assert_eq!(placed(empty, m), empty);
    assert_eq!(placed(b, glam::Mat4::IDENTITY), b);
}

fn vertex(face: u32) -> crate::viewport::scene::Vertex {
    crate::viewport::scene::Vertex {
        position: [4.5, -1.25, 7.0],
        normal: [0.0, 0.6, 0.8],
        face,
        lift: 0.0,
        uv: [1e30; 2],
    }
}

#[test]
fn face_runs_follow_the_triangles_of_each_face_in_index_order() {
    let v = [vertex(3), vertex(3), vertex(3), vertex(8), vertex(8), vertex(8)];
    let idx = [0, 1, 2, 2, 1, 0, 3, 4, 5, 0, 2, 1];
    assert_eq!(face_runs(&v, &idx), vec![(3, 0..6), (8, 6..9), (3, 9..12)]);
    assert!(face_runs(&v, &[]).is_empty());
}

#[test]
fn dressed_faces_take_slots_after_the_bodies() {
    let rows = [[0.25; 4]; 10];
    let worn = vec![vec![], vec![(5, rows), (9, rows)], vec![], vec![(2, rows)]];
    assert_eq!(face_slots(4, &worn), vec![vec![], vec![(5, 4), (9, 5)], vec![], vec![(2, 6)]]);
    assert_eq!(face_slots(3, &[]), vec![vec![], vec![], vec![]]);
}

#[test]
fn a_body_without_dressed_faces_draws_whole_and_one_with_them_draws_by_slot() {
    let runs = vec![(1, 0..9), (5, 9..15), (2, 15..21), (5, 21..24)];
    assert_eq!(face_draws(3, 24, &runs, &[]), vec![(3, 0..24)]);
    assert_eq!(face_draws(3, 24, &runs, &[(5, 11)]), vec![(3, 0..9), (11, 9..15), (3, 15..21), (11, 21..24)]);
    assert_eq!(face_draws(3, 24, &runs, &[(40, 12)]), vec![(3, 0..24)], "a face past the body draws nothing apart");
}

#[test]
fn an_orthographic_view_shades_every_pixel_along_its_axis() {
    let cam = crate::viewport::camera::Camera::default();
    let toward = (cam.eye() - cam.target).normalize();
    let [x, y, z, w] = super::view_axis(&cam, cam.ortho(1.5));
    assert!((Vec3::new(x, y, z) - toward).length() < 1e-5);
    assert_eq!(w, 1.0);
    assert_eq!(super::view_axis(&cam, glam::Mat4::perspective_rh(0.8, 1.5, 1.0, 1000.0))[3], 0.0);
    // Aiming at the eye point instead turns the chords near an orthographic silhouette into back faces.
    let lit = crate::viewport::renderer::studio_source();
    assert_eq!(lit.matches("normalize(u.eye.xyz").count(), 1, "only to_eye aims at the eye point");
    assert_eq!(lit.matches("u.eye.xyz").count(), 2, "graph_camera hands the eye point and the axis on");
}

#[test]
fn refracting_splits_the_draws_around_the_copy() {
    use super::{draw_list, Draw, Stage};
    let list = draw_list(&[0, 1], &[0, 1], |_| true, |i| i == 1);
    let of = |s: Stage| list.iter().filter(|(_, d)| s.draws(*d)).copied().collect::<Vec<_>>();
    assert_eq!(of(Stage::All), list);
    assert_eq!(of(Stage::Solid), [(0, Draw::Shaded), (1, Draw::Shaded)]);
    assert_eq!(of(Stage::Glass), [(1, Draw::GlassTint)]);
}

#[test]
fn a_rendered_picture_keeps_the_scene_and_its_analysis_and_drops_every_editing_overlay() {
    let mark = vec![super::DatumVertex::default(); 3];
    let mesh = super::super::stress_overlay::StressMesh::new(
        &[0., 0., 0., 1., 0., 0., 0., 1., 0.],
        &[0, 1, 2],
        &[0., 1., 2.],
        &[],
        (0., 2.),
    )
    .expect("one triangle");
    let stress = super::super::stress_overlay::StressDraw { mesh: std::sync::Arc::new(mesh), scale: 1.0, paint: None };
    let image = super::super::refimages::gpu::RefQuad {
        picture: ("ref".into(), true, [2, 1]),
        corners: [Vec3::ZERO, Vec3::X, Vec3::ONE, Vec3::Y],
        opacity: 1.0,
        highlight: None,
        pixels: None,
    };
    let shown = Overlay {
        hover: [Some((0, 1, true, 1.0)), None],
        stretch: Some((0, Vec3::X)),
        moved: Some((vec![true], glam::Mat4::IDENTITY)),
        datums: mark.clone(),
        datum_planes: 1,
        edges: true,
        edges_pickable: true,
        grid: Some(Default::default()),
        sketch_grid: mark.clone(),
        triad: [mark.clone(), mark.clone()],
        sketches: mark.clone(),
        clip: Some([0.0, 0.0, 1.0, 2.0]),
        materials: vec![[[0.5; 4]; 10]],
        accent: 7,
        stress: Some(stress.clone()),
        ref_images: vec![image.clone()],
        ..Default::default()
    };
    let picture = shown.for_render(false, true);
    let clean = Overlay {
        edges: false,
        clip: shown.clip,
        materials: shown.materials.clone(),
        accent: 7,
        stress: Some(stress),
        ref_images: vec![image],
        ..Default::default()
    };
    assert_eq!(picture, clean);
    let bare = shown.for_render(true, false);
    assert!(bare.edges);
    assert!(bare.ref_images.is_empty());
}

#[test]
fn the_occlusion_restarts_when_a_slot_turns_rougher_but_not_when_it_is_hovered() {
    let size = std::mem::size_of::<BodyUniforms>();
    let stride = size.next_multiple_of(256);
    let u = Uniforms::zeroed();
    let mut body = BodyUniforms::zeroed();
    body.paint = [0.5, 0.5, 0.5, 1.0];
    body.finish = [0.0, 0.2, 0.0, 0.0];
    let key = |b: &BodyUniforms, u: &Uniforms| {
        let mut bytes = vec![0; stride * 2];
        pack_body_uniform(&mut bytes, stride, 1, b);
        rough_key(&bytes, stride, u)
    };
    let before = key(&body, &u);
    let mut rougher = body;
    rougher.finish[1] = 0.6;
    assert_ne!(key(&rougher, &u), before);
    let mut graphed = body;
    graphed.graph[0] = 1.0;
    assert_ne!(key(&graphed, &u), before);
    let mut worn = body;
    worn.wear = [0.0, 0.0, 0.0, 2.0];
    assert_ne!(key(&worn, &u), before, "the edges arrived");
    let mut shaded = u;
    shaded.shade = [1.0, 0.0, 0.0, 0.0];
    assert_ne!(key(&body, &shaded), before);
    let mut hovered = body;
    hovered.hover = [3, 1, -1, 0];
    hovered.fade = [0.5, 0.0, 1.0, 0.0];
    assert_eq!(key(&hovered, &u), before);
}

#[test]
fn the_bounce_key_ignores_the_view_but_not_the_material() {
    let size = std::mem::size_of::<BodyUniforms>();
    let stride = size.next_multiple_of(256);
    let mut body = BodyUniforms::zeroed();
    body.paint = [0.5, 0.5, 0.5, 1.0];
    let key = |b: &BodyUniforms, u: &Uniforms| {
        let mut bytes = vec![0; stride * 2];
        pack_body_uniform(&mut bytes, stride, 1, b);
        bounce_key(&bytes, stride, u, &[1, 2])
    };
    let u = Uniforms::zeroed();
    let before = key(&body, &u);
    let mut turned = u;
    turned.view_proj = Mat4::from_rotation_z(0.7).to_cols_array_2d();
    turned.eye = [3.0, -2.0, 1.0, 0.01];
    turned.view_axis = [0.0, 1.0, 0.0, 1.0];
    turned.view_up = [1.0, 0.0, 0.0, 0.0];
    assert_eq!(key(&body, &turned), before);
    let mut red = body;
    red.paint = [0.8, 0.1, 0.1, 1.0];
    assert_ne!(key(&red, &u), before);
    let mut worn = body;
    worn.wear = [0.0, 0.0, 0.0, 2.0];
    assert_ne!(key(&worn, &u), before);
}

fn drawn(camera: super::super::camera::Camera, overlay: Overlay) -> super::Drawn {
    super::Drawn {
        camera,
        size: gpui::Size { width: gpui::DevicePixels(640), height: gpui::DevicePixels(480) },
        scene_revision: 3,
        uploaded: 2,
        overlay,
        background: [20, 30, 40],
        frost: Vec::new(),
        scale: 1.0,
        tangent: super::look::Tangent::now(),
        traced: false,
    }
}

#[test]
fn only_the_camera_a_move_drag_and_the_overlays_over_the_history_count_as_motion() {
    use super::super::camera::Camera;
    use super::DatumVertex;
    let base = Overlay::default();
    let grid = Some(super::super::ground::Grid { half: 10.0, cell: 1.0, ..Default::default() });
    let vertex = DatumVertex::default();
    let overlay = |f: &dyn Fn(&mut Overlay)| {
        let mut o = base.clone();
        f(&mut o);
        o
    };
    let turned = Camera { yaw: 1.0, ..Camera::default() };
    let cases: Vec<(&str, Camera, Overlay, bool, bool)> = vec![
        ("nothing", Camera::default(), base.clone(), false, true),
        ("camera", turned.clone(), base.clone(), false, true),
        (
            "moved",
            Camera::default(),
            overlay(&|o| o.moved = Some((vec![true], Mat4::from_translation(Vec3::X)))),
            false,
            true,
        ),
        ("datums", Camera::default(), overlay(&|o| o.datums = vec![vertex]), false, true),
        ("datum planes", Camera::default(), overlay(&|o| o.datum_planes = 4), false, true),
        ("datums on top", Camera::default(), overlay(&|o| o.datums_on_top = true), false, true),
        ("edges", Camera::default(), overlay(&|o| o.edges = !o.edges), false, true),
        ("pickable edges", Camera::default(), overlay(&|o| o.edges_pickable = true), false, true),
        ("thin edges", Camera::default(), overlay(&|o| o.thin_edges = 1.0), false, true),
        ("sketch grid", Camera::default(), overlay(&|o| o.sketch_grid = vec![vertex]), false, true),
        ("triad", Camera::default(), overlay(&|o| o.triad[0] = vec![vertex]), false, true),
        ("sketches", Camera::default(), overlay(&|o| o.sketches = vec![vertex]), false, true),
        ("sketches on top", Camera::default(), overlay(&|o| o.sketches_on_top = true), false, true),
        ("grid over the history", Camera::default(), overlay(&|o| o.grid = grid), false, true),
        ("grid in the scene", Camera::default(), overlay(&|o| o.grid = grid), true, false),
        ("camera with the grid in the scene", turned.clone(), base.clone(), true, true),
        ("clip", Camera::default(), overlay(&|o| o.clip = Some([0.0, 0.0, 1.0, 0.5])), false, false),
        ("look", Camera::default(), overlay(&|o| o.look.zebra = Some(Default::default())), false, false),
        (
            "lights",
            Camera::default(),
            overlay(&|o| {
                o.lights = vec![super::super::lights::Light::new(super::super::lights::Kind::Point, "a", "A")]
            }),
            false,
            false,
        ),
        ("materials", Camera::default(), overlay(&|o| o.materials = vec![[[0.5; 4]; 10]]), false, false),
        ("hover", Camera::default(), overlay(&|o| o.hover[0] = Some((0, 1, false, 1.0))), false, false),
        ("stretch", Camera::default(), overlay(&|o| o.stretch = Some((0, Vec3::Z))), false, false),
        ("shade", Camera::default(), overlay(&|o| o.shade = Some([1.0; 4])), false, false),
        ("accent", Camera::default(), overlay(&|o| o.accent = 0xff0000), false, false),
        ("selection", Camera::default(), overlay(&|o| o.selection_revision = 9), false, false),
    ];
    for (name, camera, next, grid_in_scene, want) in cases {
        let mut last = drawn(Camera::default(), base.clone());
        let mut next = drawn(camera, next);
        let kept = next.overlay.clone();
        assert_eq!(super::moved_only(&mut last, &mut next, grid_in_scene), want, "{name}");
        assert!(last.overlay == base && next.overlay == kept, "{name}: the swap is undone");
    }
}

/// A PC without Vulkan draws through OpenGL, which has no way to say some of WGSL.
#[test]
fn every_shader_translates_for_opengl() {
    use gpui_wgpu::wgpu::naga::{back, back::glsl, front, proc::BoundsCheckPolicies, valid};
    let (srgb, hdr) = (include_str!("srgb.wgsl"), include_str!("hdr.wgsl"));
    let shaders = [
        ("viewport", super::viewport_source()),
        ("studio", super::studio_source_with(true)),
        ("studio without area lights", super::studio_source_with(false)),
        ("ao", include_str!("ao.wgsl").into()),
        ("bloom", [include_str!("bloom.wgsl"), srgb].concat()),
        ("blur", include_str!("blur.wgsl").into()),
        ("bounce", [include_str!("bounce.wgsl"), srgb, hdr].concat()),
        ("probes", [include_str!("probes.wgsl"), hdr].concat()),
        ("env backdrop", crate::viewport::env_backdrop::source()),
        ("jitter", include_str!("jitter.wgsl").into()),
        ("over trace", include_str!("over_trace.wgsl").into()),
        ("refimage", [include_str!("refimage.wgsl"), srgb].concat()),
        ("reflect", [include_str!("reflect.wgsl"), srgb, hdr].concat()),
        ("refract", [include_str!("refract.wgsl"), srgb].concat()),
        ("shadow", include_str!("shadow.wgsl").into()),
        ("stress", [include_str!("stress.wgsl"), srgb].concat()),
        ("taa", [include_str!("taa.wgsl"), hdr].concat()),
    ];
    let mut wrong = vec![];
    for (name, source) in shaders {
        let module = front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{name}: {e}"));
        let info = valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        for entry in &module.entry_points {
            let options = glsl::Options { version: glsl::Version::Desktop(430), ..Default::default() };
            let mut out = String::new();
            let at =
                glsl::PipelineOptions { shader_stage: entry.stage, entry_point: entry.name.clone(), multiview: None };
            let policies = BoundsCheckPolicies::default();
            let picked = Some((entry.stage, entry.name.as_str()));
            let (module, info) =
                back::pipeline_constants::process_overrides(&module, &info, picked, &Default::default()).unwrap();
            let done = glsl::Writer::new(&mut out, &module, &info, &options, &at, policies).and_then(|mut w| w.write());
            if let Err(e) = done {
                wrong.push(format!("{name} {}: {e}", entry.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
