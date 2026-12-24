use super::*;
use std::f32::consts::PI;

/// The integral of `f(l) cos` over a one sided rect, by a fine grid over its area.
fn brute(p: Vec3, c: Vec3, u: Vec3, v: Vec3, f: impl Fn(Vec3) -> f32) -> f32 {
    let n = 400;
    let shine = u.cross(v).normalize();
    let area = 4.0 * u.length() * v.length();
    let mut sum = 0.0f64;
    for i in 0..n {
        for j in 0..n {
            let s = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let t = (j as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let x = c + u * s + v * t - p;
            let d = x.length();
            let l = x / d;
            let cos_e = shine.dot(-l);
            if cos_e <= 0.0 {
                continue;
            }
            sum += f64::from(f(l) * cos_e / (d * d));
        }
    }
    (sum * f64::from(area) / f64::from(n * n)) as f32
}

fn ggx(n: Vec3, v: Vec3, l: Vec3, rough: f32) -> f32 {
    let nl = n.dot(l);
    let nv = n.dot(v);
    if nl <= 0.0 || nv <= 0.0 {
        return 0.0;
    }
    let h = (l + v).normalize();
    let nh = n.dot(h);
    let a2 = rough.powi(4);
    let dn = nh * nh * (a2 - 1.0) + 1.0;
    let d = a2 / (PI * dn * dn);
    let lambda = |c: f32| (-1.0 + (1.0 + a2 * (1.0 - c * c) / (c * c)).sqrt()) * 0.5;
    let g = 1.0 / (1.0 + lambda(nl) + lambda(nv));
    d * g / (4.0 * nl * nv)
}

fn view(deg: f32) -> Vec3 {
    let r = deg.to_radians();
    Vec3::new(r.sin(), 0.0, r.cos())
}

fn rel(a: f32, b: f32) -> f32 {
    (a / b - 1.0).abs()
}

#[test]
fn the_tables_load_as_matrices_that_flatten_a_smooth_lobe() {
    let (m, a) = ltc_sample(0.0, 1.0);
    assert!((m[0] - 1.0).abs() < 1e-3 && m[3] < 1e-3, "{m:?}");
    assert!((a[0] - 1.0).abs() < 1e-3, "{a:?}");
    let (rough, _) = ltc_sample(1.0, 1.0);
    assert!(rough[3] > 0.5, "{rough:?}");
    for i in 0..=20 {
        let (m, a) = ltc_sample(i as f32 / 20.0, 1.0 - i as f32 / 25.0);
        assert!(m.iter().chain(&a).all(|x| x.is_finite()));
    }
}

#[test]
fn the_diffuse_form_factor_matches_the_brute_force_integral() {
    let n = Vec3::Z;
    let cases = [
        (Vec3::new(0.0, 0.0, 300.0), Vec3::X * 50.0, Vec3::Y * 80.0, 0.01),
        (Vec3::new(200.0, -100.0, 250.0), Vec3::X * 120.0, Vec3::Y * 40.0, 0.03),
        (Vec3::new(0.0, 0.0, 40.0), Vec3::X * 200.0, Vec3::Y * 200.0, 0.03),
    ];
    for (c, u, v, tol) in cases {
        // Shining down at the point.
        let (u, v) = if u.cross(v).z < 0.0 { (u, v) } else { (v, u) };
        let lt = ltc(n, view(30.0), 0.5);
        let got = quad(lt.diffuse, rect(c, u, v));
        let want = brute(Vec3::ZERO, c, u, v, |l| n.dot(l).max(0.0) / PI);
        assert!(rel(got, want) < tol, "{c} got {got} want {want}");
    }
}

#[test]
fn a_rect_half_under_the_horizon_is_clipped_close_to_the_true_share() {
    let n = Vec3::Z;
    let c = Vec3::new(300.0, 0.0, 0.0);
    let (u, v) = (Vec3::Z * 100.0, Vec3::Y * 100.0);
    let (u, v) = if u.cross(v).x < 0.0 { (u, v) } else { (v, u) };
    let got = quad(ltc(n, view(0.0), 1.0).diffuse, rect(c, u, v));
    let want = brute(Vec3::ZERO, c, u, v, |l| n.dot(l).max(0.0) / PI);
    // The cheap clip of the sphere approximation runs high here, about a third over at the worst.
    assert!(rel(got, want) < 0.4, "got {got} want {want}");
}

#[test]
fn the_rect_seen_from_behind_gives_nothing_by_its_winding() {
    let lt = ltc(Vec3::Z, view(20.0), 0.5);
    let (c, u, v) = (Vec3::new(0.0, 0.0, 300.0), Vec3::X * 50.0, Vec3::Y * 50.0);
    let front = quad(lt.diffuse, rect(c, v, u));
    let back = quad(lt.diffuse, rect(c, u, v));
    assert!(front > 0.0);
    assert!(back < front * 0.01, "{back} {front}");
}

#[test]
fn the_ggx_lobe_over_a_rect_matches_the_brute_force_integral() {
    let n = Vec3::Z;
    for (rough, deg, tol) in [(0.8, 0.0, 0.08), (0.5, 30.0, 0.1), (0.35, 45.0, 0.15), (0.6, 60.0, 0.12)] {
        let v = view(deg);
        let r = Vec3::new(-v.x, -v.y, v.z);
        let c = r * 400.0 + Vec3::new(0.0, 30.0, 0.0);
        let u = r.cross(Vec3::Y).normalize() * 90.0;
        let w = Vec3::Y * 60.0;
        let (u, w) = if u.cross(w).dot(r) < 0.0 { (u, w) } else { (w, u) };
        let lt = ltc(n, v, rough);
        let got = quad(lt.spec, rect(c, u, w)) * lt.fresnel[0];
        let want = brute(Vec3::ZERO, c, u, w, |l| ggx(n, v, l, rough) * n.dot(l).max(0.0));
        assert!(rel(got, want) < tol, "rough {rough} view {deg}: got {got} want {want}");
    }
}

#[test]
fn a_sphere_as_a_turned_square_gives_the_spheres_irradiance() {
    let n = Vec3::Z;
    let lt = ltc(n, view(10.0), 0.5);
    for (dist, radius, tilt) in [(500.0f32, 50.0f32, 20.0f32), (200.0, 80.0, 0.0), (1000.0, 5.0, 50.0)] {
        let w = view(tilt);
        let sin = radius / dist;
        let want = sin * sin * w.z;
        for turn in [0.0, 0.4, 1.1] {
            let got = quad(lt.diffuse, disc(w, sphere_tan(dist, radius), turn));
            assert!(rel(got, want) < 0.04, "{dist} {radius} {tilt} {turn}: got {got} want {want}");
        }
    }
}

#[test]
fn a_sun_disc_gives_its_strength_times_the_cosine() {
    let mut sun = Light::new(Kind::Sun, "s", "s");
    sun.direction = [0.0, 0.0, -1.0];
    sun.angle = 2.0;
    sun.power = 3.0;
    let rows = lamp_rows(&[sun]);
    assert_eq!(rows[0][3], SUN);
    let tan_r = rows[1][3];
    let e = rows[2][0];
    let n = view(30.0);
    let lt = ltc(n, view(0.0), 0.5);
    let ff = quad(lt.diffuse, disc(Vec3::Z, tan_r, 0.3));
    assert!(rel(PI * e * ff, 3.0 * 30f32.to_radians().cos()) < 0.01, "{}", PI * e * ff);
}

#[test]
fn lamp_rows_carry_the_tracers_sizes_and_radiance() {
    let mut area = Light::new(Kind::Area, "a", "a");
    area.size = [40.0, 20.0];
    area.power = 5.0;
    let mut ball = Light::new(Kind::Point, "b", "b");
    ball.radius = 10.0;
    let mut dot = Light::new(Kind::Spot, "c", "c");
    dot.radius = 0.0;
    let rows = lamp_rows(&[area.clone(), ball.clone(), dot]);
    let p = fundacad_tracer::lamps::pack(&[area.lamp()], [0.0; 3]);
    assert_eq!(rows[0], [p[3][0], p[3][1], p[3][2], RECT]);
    assert_eq!(rows[1][..3], p[4][..3]);
    assert_eq!(rows[2][..3], p[2][..3]);
    let u = Vec3::from_slice(&rows[0][..3]);
    let v = Vec3::from_slice(&rows[1][..3]);
    assert!((u.length() - 20.0).abs() < 1e-3 && (v.length() - 10.0).abs() < 1e-3);
    assert!(u.cross(v).normalize().dot(Vec3::from(area.direction.map(|x| x as f32))) > 0.999);
    let radiance = fundacad_tracer::lamps::point_intensity(ball.power as f32) / (PI * 100.0);
    assert_eq!(rows[3][3], SPHERE);
    assert_eq!(rows[4][3], 10.0);
    assert!(rel(rows[5][0], radiance) < 1e-5);
    assert_eq!(rows[6..9], [[0.0; 4]; 3], "a lamp without a size stays a point");
}

#[test]
fn off_and_bad_input_give_uniforms_that_equal_themselves() {
    let mut l = Light::new(Kind::Area, "a", "a");
    l.size = [f64::NAN, 5.0];
    let bad = Emitter { centre: Vec3::NAN, u: Vec3::X, v: Vec3::Y, radiance: Vec3::ONE };
    let u = uniforms(true, &lamp_rows(&[l.clone()]), &[bad]);
    assert_eq!(u, u);
    assert_eq!(u.info[1], 0.0);
    assert_eq!(uniforms(false, &lamp_rows(&[l]), &[]), AreaUniforms::default());
    let dot = Light { radius: 0.0, ..Light::new(Kind::Point, "d", "d") };
    let ball = Light { radius: 5.0, ..dot.clone() };
    assert_eq!(
        uniforms(true, &lamp_rows(&[dot]), &[]).info[2],
        0.0,
        "no area to light by, the shader skips its tables"
    );
    assert_eq!(uniforms(true, &lamp_rows(&[ball]), &[]).info[2], 1.0);
}

fn cube(at: Vec3, half: f32, turn: f32) -> Vec<[Vec3; 3]> {
    let r = glam::Quat::from_rotation_z(turn);
    let mut out = Vec::new();
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        for sign in [1.0, -1.0] {
            let n = axis * sign;
            let a = n.any_orthonormal_vector();
            let b = n.cross(a);
            let c = n * half;
            let q =
                [c - a * half - b * half, c + a * half - b * half, c + a * half + b * half, c - a * half + b * half];
            let q = q.map(|p| at + r * p);
            out.push([q[0], q[1], q[2]]);
            out.push([q[0], q[2], q[3]]);
        }
    }
    out
}

#[test]
fn a_glowing_cube_lights_through_its_six_faces_at_its_own_radiance() {
    let l = Vec3::new(2.0, 1.0, 0.5);
    let tris: Vec<Glow> = cube(Vec3::new(10.0, 20.0, 30.0), 5.0, 0.3).into_iter().map(|t| (t, l)).collect();
    let faces = proxy(&tris);
    assert_eq!(faces.len(), 6);
    for f in &faces {
        assert!((f.radiance - l).length() < 1e-3, "{:?}", f.radiance);
        assert!((f.u.length() - 5.0).abs() < 1e-2 && (f.v.length() - 5.0).abs() < 1e-2);
        let out = f.u.cross(f.v).normalize();
        assert!(out.dot(f.centre - Vec3::new(10.0, 20.0, 30.0)) > 4.9, "{f:?}");
    }
}

#[test]
fn a_one_sided_glowing_panel_is_one_rect_shining_its_way() {
    let l = Vec3::ONE;
    let q =
        [Vec3::new(0.0, 0.0, 0.0), Vec3::new(40.0, 0.0, 0.0), Vec3::new(40.0, 20.0, 0.0), Vec3::new(0.0, 20.0, 0.0)];
    let tris = vec![([q[0], q[1], q[2]], l), ([q[0], q[2], q[3]], l)];
    let faces = proxy(&tris);
    assert_eq!(faces.len(), 1);
    let f = faces[0];
    assert!((f.centre - Vec3::new(20.0, 10.0, 0.0)).length() < 1e-3);
    assert!(f.u.cross(f.v).normalize().dot(Vec3::Z) > 0.999);
    assert!((f.radiance - l).length() < 1e-3);
}

#[test]
fn the_box_of_a_sphere_sends_its_power_up_to_the_boxes_corner_gain() {
    // A sphere of radius r glowing at L sends pi r² L toward any far point. Its box matches that along an axis and
    // sends up to sqrt 3 times more toward a corner, as each face carries its full projected power.
    let (r, rings, segs) = (10.0f32, 24, 48);
    let at = |i: usize, j: usize| {
        let t = PI * i as f32 / rings as f32;
        let p = 2.0 * PI * j as f32 / segs as f32;
        Vec3::new(t.sin() * p.cos(), t.sin() * p.sin(), t.cos()) * r
    };
    let mut tris = Vec::new();
    for i in 0..rings {
        for j in 0..segs {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            tris.push(([a, b, c], Vec3::ONE));
            tris.push(([a, c, d], Vec3::ONE));
        }
    }
    let faces = proxy(&tris);
    let p = Vec3::new(3000.0, 1000.0, 2000.0);
    let n = -p.normalize();
    let lt = ltc(n, -n, 1.0);
    let got: f32 = faces
        .iter()
        .filter(|f| f.u.cross(f.v).dot(p - f.centre) > 0.0)
        .map(|f| quad(lt.diffuse, rect(f.centre - p, f.u, f.v)) * f.radiance.x)
        .sum();
    let want = r * r / p.length_squared();
    assert!(got > want * 0.95 && got < want * 3f32.sqrt() * 1.05, "got {got} want {want}");
}

#[test]
fn the_strongest_bodies_come_first_and_whole() {
    let face = |k: f32| Emitter { centre: Vec3::ZERO, u: Vec3::X, v: Vec3::Y, radiance: Vec3::splat(k) };
    let dim = vec![face(1.0); 2];
    let bright = vec![face(5.0); 6];
    let mid = vec![face(3.0); 7];
    let out = strongest(vec![dim.clone(), bright, mid, vec![face(0.0)]]);
    assert_eq!(out.len(), 8);
    assert_eq!(out[0].radiance.x, 5.0);
    assert_eq!(out[6].radiance.x, 1.0, "the middle body does not fit whole, the dim one does");
    assert!(strongest(vec![vec![face(1.0); MAX_EMITTERS + 1]]).is_empty());
}

#[test]
fn glowing_picks_the_triangles_of_glowing_faces() {
    let positions = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0];
    let indices = [0, 1, 2, 1, 3, 2];
    let tris = glowing(&positions, &indices, &[4, 7], |f| (f == 7).then_some(Vec3::ONE));
    assert_eq!(tris.len(), 1);
    assert_eq!(tris[0].0[1], Vec3::new(1.0, 1.0, 0.0));
}

#[test]
fn principal_axes_follow_a_long_thin_spread() {
    let d = Vec3::new(1.0, 1.0, 0.0).normalize();
    let m = |i: usize, j: usize| d[i] * d[j] * 100.0 + if i == j { 1.0 } else { 0.0 };
    let axes = principal_axes([[m(0, 0), m(0, 1), m(0, 2)], [m(1, 0), m(1, 1), m(1, 2)], [m(2, 0), m(2, 1), m(2, 2)]]);
    assert!(axes[0].dot(d).abs() > 0.999, "{axes:?}");
    assert!((axes[0].cross(axes[1]) - axes[2]).length() < 1e-4);
}

fn validated(source: &str) -> gpui_wgpu::wgpu::naga::Module {
    use gpui_wgpu::wgpu::naga;
    let module = naga::front::wgsl::parse_str(source).expect("parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("validates");
    module
}

#[test]
fn the_studio_validates_with_and_without_area_lights() {
    validated(&crate::viewport::renderer::studio_source_with(true));
    validated(&crate::viewport::renderer::studio_source_with(false));
}

#[test]
fn the_area_uniform_matches_the_shader_field_for_field() {
    use gpui_wgpu::wgpu::naga;
    use std::mem::offset_of;
    let module = validated(&crate::viewport::renderer::studio_source_with(true));
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
            (Some(n), naga::TypeInner::Struct { members, span }) if n == "AreaLights" => Some((members.clone(), *span)),
            _ => None,
        })
        .expect("area_lights.wgsl has AreaLights");
    let rust = [
        ("info", offset_of!(AreaUniforms, info)),
        ("lamps", offset_of!(AreaUniforms, lamps)),
        ("emitters", offset_of!(AreaUniforms, emitters)),
    ];
    let wgsl: Vec<_> = members.iter().map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize)).collect();
    assert_eq!(wgsl, rust.map(|(n, o)| (n.to_string(), o)).to_vec());
    assert_eq!(span as usize, std::mem::size_of::<AreaUniforms>());
}

fn now<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

/// Builds the studio with its area lights and prepares a frame with a rect, a sphere and a glowing box on every
/// backend found, DX12 once with FXC and once with the compiler wgpu picks itself.
#[test]
#[ignore = "needs a GPU"]
fn the_area_lights_build_on_every_backend() {
    use super::super::shadow::{Scene, StudioGpu, Targets};
    use gpui_wgpu::wgpu;
    let mut ran = 0;
    for (backends, fxc) in [
        (wgpu::Backends::VULKAN, false),
        (wgpu::Backends::DX12, true),
        (wgpu::Backends::DX12, false),
        (wgpu::Backends::GL, false),
    ] {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        if fxc {
            desc.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
        }
        let instance = wgpu::Instance::new(desc);
        let Ok(adapter) = now(instance.request_adapter(&Default::default())) else { continue };
        let info = adapter.get_info();
        let Ok((device, queue)) = now(adapter.request_device(&Default::default())) else { continue };
        retry();
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let uniform = |dynamic| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: None,
            },
            count: None,
        };
        let main = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[uniform(false)] });
        let body = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[uniform(true)] });
        let targets = Targets {
            format: wgpu::TextureFormat::Bgra8Unorm,
            depth: wgpu::TextureFormat::Depth24PlusStencil8,
            samples: 4,
            float: super::super::shadow::float_targets(&adapter),
        };
        let started = std::time::Instant::now();
        let mut studio = StudioGpu::new(&device, &queue, &main, &body, targets);
        let built = started.elapsed();
        let mut rect = Light::new(Kind::Area, "a", "a");
        rect.position = [0.0, -200.0, 300.0];
        let mut ball = Light::new(Kind::Point, "b", "b");
        ball.radius = 20.0;
        let lights = [rect, ball];
        let tris: Vec<Glow> = cube(Vec3::ZERO, 10.0, 0.0).into_iter().map(|t| (t, Vec3::ONE)).collect();
        let emitters = proxy(&tris);
        let scene = Scene { lights: &lights, background: [0.0; 4], casters: 0, emitters: &emitters };
        let look = super::super::studio_look::StudioLook {
            room: super::super::trace::rooms::Room::Studio,
            pano: None,
            turn: 0.0,
            behind: false,
            key: [0.4, -0.6, 1.0],
            shadows: true,
            floor: true,
            bloom: 0.0,
            refraction: Default::default(),
        };
        let bounds = Some((Vec3::splat(-10.0), Vec3::splat(10.0)));
        studio.prepare(&device, &queue, look, bounds, 1, &[], f32::MAX, &scene);
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let error = now(internal.pop()).or(now(validation.pop()));
        assert!(error.is_none(), "{:?} fxc {fxc}: {error}", info.backend, error = error.unwrap());
        eprintln!(
            "studio built on {:?} {} fxc {fxc} in {built:?}, area lights {}",
            info.backend,
            info.name,
            studio.area_lit()
        );
        assert!(studio.area_lit() || !enabled(), "{:?} fxc {fxc}: the area lights did not build", info.backend);
        ran += 1;
    }
    assert!(ran > 0, "no adapter");
}

#[test]
fn a_moved_body_lights_from_where_the_drag_carries_it() {
    let panel = Emitter { centre: Vec3::new(1.0, 0.0, 0.0), u: Vec3::X, v: Vec3::Y, radiance: Vec3::ONE };
    let boxes = vec![(0, vec![panel]), (2, vec![panel])];
    let m = glam::Mat4::from_translation(Vec3::new(0.0, 0.0, 50.0)) * glam::Mat4::from_rotation_x(PI);
    let moved = (vec![false, false, true], m);
    let out = placed(&boxes, None, Some(&moved));
    assert_eq!(out[0], panel, "body 0 stays");
    assert!((out[1].centre - Vec3::new(1.0, 0.0, 50.0)).length() < 1e-4);
    assert!(out[1].u.cross(out[1].v).dot(Vec3::Z) < -0.999, "turned over it shines down");
    let mirror = placed(&boxes, None, Some(&(vec![true], glam::Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0)))));
    assert!(mirror[0].u.cross(mirror[0].v).dot(Vec3::Z) < -0.999, "a mirror keeps the face shining out");
    assert_eq!(placed(&boxes, Some(2), None), vec![panel], "a stretched body is left out");
}

#[test]
fn a_glow_that_casts_no_light_lights_nothing_else() {
    use super::super::material::{glows, gpu, lights_others, Finish};
    let lamp = Finish { emission_strength: 2.0, ..Finish::plain(0xffffff) };
    let dark = Finish { casts_light: false, ..lamp.clone() };
    assert!(lights_others(&gpu(Some(&lamp))));
    assert!(glows(&gpu(Some(&dark))), "it still glows on its own surface");
    assert!(!lights_others(&gpu(Some(&dark))));
}

#[test]
fn a_dark_body_with_a_colored_glow_lights_in_the_glows_color() {
    use super::super::material::{finish_of, gpu, radiance};
    let lit = |id: &str, more: serde_json::Value| {
        let mut m = serde_json::json!({"id": id, "color": "#202020", "surfaceGraph": {"output": "o", "nodes": [
            {"id": "c", "type": "rgb", "params": {"color": "#0000ff"}},
            {"id": "v", "type": "value", "params": {"value": 0.5}},
            {"id": "p", "type": "principled", "in": {"emission": if id == "value" { "v" } else { "c" }}},
            {"id": "o", "type": "output", "in": {"surface": "p"}}
        ]}});
        m.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let f = finish_of(&m).unwrap();
        radiance(&gpu(Some(&f)), Some(&f.graph))
    };
    assert_eq!(lit("color", serde_json::json!({})), Some(Vec3::new(0.0, 0.0, 4.0)));
    assert_eq!(lit("quiet", serde_json::json!({"castsLight": false})), None);
    let gray = crate::viewport::look::linear(0x202020, 1.0)[0];
    assert_eq!(lit("value", serde_json::json!({})), Some(Vec3::splat(gray * 2.0)), "a value lights in the base color");
    let plain =
        super::super::material::Finish { emission_strength: 2.0, ..super::super::material::Finish::plain(0x202020) };
    assert_eq!(radiance(&gpu(Some(&plain)), None), Some(Vec3::splat(gray * 2.0)));
}
