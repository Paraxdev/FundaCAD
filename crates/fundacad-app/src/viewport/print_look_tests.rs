//! The Printed look in Realtime beside the path traced picture of the same bodies, camera and light.

use super::*;
use crate::viewport::look::PRINT_LINE_WIDTH;

const LAYER: f32 = 1.0;

struct Print {
    name: &'static str,
    case: Case,
    /// None wears the plain look of a body without a material.
    finish: Option<Finish>,
}

fn prints(aspect: f32) -> Vec<Print> {
    let soft = {
        let m = crate::viewport::trace::studio_ball::soft_box([14.0, 11.0, 12.0], 2.0);
        let at = Vec3::new(-30.0, 6.0, 12.0);
        let p = m.positions.iter().map(|p| Vec3::from(*p) + at).collect();
        body("box", p, m.normals.iter().map(|n| Vec3::from(*n)).collect(), m.indices)
    };
    let slope = std::f32::consts::FRAC_1_SQRT_2;
    let cone = [
        ([0.0, 0.0], [0.0, -1.0]),
        ([18.0, 0.0], [0.0, -1.0]),
        ([18.0, 0.0], [slope, slope]),
        ([4.0, 14.0], [slope, slope]),
        ([4.0, 14.0], [0.0, 1.0]),
        ([0.0, 14.0], [0.0, 1.0]),
    ];
    let shapes =
        [soft, ball("ball", Vec3::new(2.0, -2.0, 13.0), 13.0), turned("cone", Vec3::new(35.0, 4.0, 0.0), &cone, 96)]
            .map(Arc::new);
    let coated = Finish {
        metallic: 0.0,
        roughness: 0.5,
        coat_weight: 1.0,
        coat_roughness: 0.08,
        coat_ior: 1.5,
        ..Finish::plain(0xb8482c)
    };
    let metal = Finish { metallic: 1.0, roughness: 0.3, ..Finish::plain(0xb09050) };
    [
        ("plain", None),
        ("matte", Some(Finish { roughness: 0.7, ..Finish::plain(0x3070a0) })),
        ("coated", Some(coated)),
        ("metal", Some(metal)),
    ]
    .map(|(name, finish)| {
        let worn = finish.clone().unwrap_or_else(|| Finish::plain(0xffffff));
        let bodies: Vec<_> = shapes.iter().map(|b| (b.clone(), worn.clone())).collect();
        let cam = framed(&bodies, aspect);
        let case = Case { name: name.into(), bodies, cam, back: LIGHT, room: Room::Softbox, behind: false };
        Print { name, case, finish }
    })
    .into()
}

fn realtime((r, scene): (&mut Renderer, &mut Scene), p: &Print, (w, h): (u32, u32), printed: f32) -> Vec<u8> {
    scene.set(&p.case.bodies.iter().map(|b| b.0.clone()).collect::<Vec<_>>());
    crate::viewport::clip::set_content(scene, None);
    r.set_background(p.case.back);
    let mut over = overlay(&p.case, Refraction::Full);
    over.look.printed = printed;
    over.look.studio.as_mut().unwrap().floor = false;
    over.look.brightness = 1.0;
    over.materials = p.case.bodies.iter().map(|_| material::gpu(p.finish.as_ref())).collect();
    let px = size(DevicePixels(w as i32), DevicePixels(h as i32));
    for _ in 0..500 {
        let got = r.picture(scene, &p.case.cam, &over, px);
        if !r.env_pending() && !r.uploading() {
            return got.read().expect("a picture");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the room never baked");
}

fn path_traced(p: &Print, (w, h): (u32, u32), printed: f32) -> Vec<u8> {
    let mut scene = Scene::default();
    scene.set(&p.case.bodies.iter().map(|b| b.0.clone()).collect::<Vec<_>>());
    let (lo, _) = scene.aabb().unwrap();
    crate::viewport::clip::set_content(&scene, None);
    let mut t = fundacad_tracer::Tracer::new(Default::default()).expect("a tracer");
    t.resize(w, h);
    let desc = |b: &Arc<Body>| {
        let mut d = feed::body_desc(b, p.finish.as_ref(), Flags::default(), &[]);
        if printed > 0.0 {
            feed::print(&mut d.materials, p.finish.is_some());
        }
        d
    };
    for key in t.set_bodies(p.case.bodies.iter().map(|(b, _)| desc(b)).collect()) {
        let (b, _) = p.case.bodies.iter().find(|(b, _)| feed::mesh_key(b, &[]) == key).expect("asked for");
        t.add_mesh(&key, feed::mesh_of(b, &[]));
    }
    t.set_camera(feed::camera_of(&p.case.cam, w as f32 / h as f32));
    let env = feed::Env::of(&TracePrefs { room: p.case.room, ..Default::default() });
    let key = crate::viewport::studio::Studio::default().key();
    let back = feed::background_of(p.case.back);
    let mut look = feed::look_of(1.0, key, back, None, Default::default(), env);
    look.print = [printed, lo.z, PRINT_LINE_WIDTH];
    t.set_look(look);
    t.set_environment(Some(feed::environment_of((p.case.room, None, false))));
    t.apply();
    for _ in 0..12 {
        t.render_samples(64);
    }
    t.resolve()
}

fn light(px: &[u8]) -> Vec<f32> {
    let lin = |v: u8| (f32::from(v) / 255.0).powf(2.2);
    px.chunks_exact(4).map(|p| 0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2])).collect()
}

/// What the lines do to the light of every pixel of the bodies, as a share of what it is without them.
fn lines(printed: &[u8], plain: &[u8], inside: &[bool]) -> Vec<f32> {
    let (a, b) = (light(printed), light(plain));
    (0..a.len()).filter(|&i| inside[i]).map(|i| (a[i] + 0.01) / (b[i] + 0.01)).collect()
}

/// The mean of `a` and of `b`, how far each strays from its mean, and how alike they stray.
fn alike(a: &[f32], b: &[f32]) -> ([f32; 2], [f32; 2], f32) {
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let (ma, mb) = (mean(a), mean(b));
    let with = |x: &[f32], mx: f32, y: &[f32], my: f32| {
        x.iter().zip(y).map(|(x, y)| (x - mx) * (y - my)).sum::<f32>() / x.len() as f32
    };
    let (sa, sb) = (with(a, ma, a, ma).sqrt(), with(b, mb, b, mb).sqrt());
    ([ma, mb], [sa, sb], with(a, ma, b, mb) / (sa * sb))
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS for the pictures"]
fn a_print_looks_the_same_in_realtime_and_path_traced() {
    set_sketch_flat(false);
    let at = (1100, 560);
    let (mut r, mut scene) = (renderer(), Scene::default());
    for p in prints(at.0 as f32 / at.1 as f32) {
        let real = [LAYER, 0.0].map(|l| realtime((&mut r, &mut scene), &p, at, l));
        let path = [LAYER, 0.0].map(|l| path_traced(&p, at, l));
        for (mode, [lined, plain]) in [("realtime", &real), ("traced", &path)] {
            keep(&format!("print-{}-{mode}", p.name), lined, at);
            keep(&format!("print-{}-{mode}-off", p.name), plain, at);
        }
        let inside = inside(&real[1], &path[1], at);
        let (means, strays, same) = alike(&lines(&real[0], &real[1], &inside), &lines(&path[0], &path[1], &inside));
        let whole = [&real[0], &path[0], &real[1], &path[1]].map(|px| {
            let l = light(px);
            let on: Vec<f32> = (0..l.len()).filter(|&i| inside[i]).map(|i| l[i]).collect();
            on.iter().sum::<f32>() / on.len() as f32
        });
        println!("{}: lines keep {means:.3?} of the light and stray {strays:.3?}, alike {same:.3}, printed {:.3?} plain {:.3?}",
            p.name, &whole[..2], &whole[2..]);
        // A metal shows its own steps in its steps when path traced, which Realtime has no light for.
        let (off, like) = if p.name == "metal" { (0.09, 0.7) } else { (0.05, 0.9) };
        assert!((means[0] - means[1]).abs() < off, "{}: {means:?}", p.name);
        assert!(same > like, "{}: alike {same}", p.name);
    }
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS for the pictures"]
fn a_prop_stays_smooth_beside_a_print() {
    use crate::viewport::props::{Kind, Prop, Shown};
    set_sketch_flat(false);
    let at = (600, 300);
    let p = &prints(at.0 as f32 / at.1 as f32)[0];
    let (mut r, mut scene) = (renderer(), Scene::default());
    let model = ball("ball", Vec3::new(-24.0, 0.0, 13.0), 13.0);
    let mut over = overlay(&p.case, Refraction::Full);
    let studio = over.look.studio.as_mut().unwrap();
    (studio.floor, studio.shadows) = (false, false);
    over.materials = vec![material::gpu(None); 2];
    let mut props = Shown::default();
    props.set(vec![Prop {
        id: "prop-1".into(),
        name: String::new(),
        kind: Kind::Sphere,
        position: glam::DVec3::new(24.0, 0.0, 13.0),
        turn: glam::DVec3::ZERO,
        size: glam::DVec3::splat(26.0),
        visible: true,
    }]);
    over.props = props;
    scene.set(&[Arc::new(model)]);
    crate::viewport::clip::set_content(&scene, None);
    let cam =
        Camera { target: Vec3::new(0.0, 0.0, 13.0), yaw: -std::f32::consts::FRAC_PI_2, pitch: 0.4, distance: 90.0 };
    let px = size(DevicePixels(at.0 as i32), DevicePixels(at.1 as i32));
    let [lined, plain] = [2.0, 0.0].map(|layer| {
        over.look.printed = layer;
        loop {
            let got = r.picture(&scene, &cam, &over, px);
            if !r.env_pending() && !r.uploading() {
                break got.read().expect("a picture");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    });
    keep("print-prop", &lined, at);
    let changed = |left: bool| {
        let far = |i: &usize| (0..3).any(|k| lined[i * 4 + k].abs_diff(plain[i * 4 + k]) > 24);
        (0..plain.len() / 4).filter(|i| (i % (at.0 as usize) < at.0 as usize / 2) == left).filter(far).count()
    };
    let (model, prop) = (changed(true), changed(false));
    println!("changed on the model {model}, on the prop {prop}");
    assert!(model > 1000 && prop * 50 < model);
}

/// The pixels the bodies cover in both pictures, a little in from their outline.
fn inside(a: &[u8], b: &[u8], (w, h): (u32, u32)) -> Vec<bool> {
    let (w, h) = (w as usize, h as usize);
    let open = |px: &[u8], i: usize| (0..3).all(|k| px[i * 4 + k].abs_diff(px[k]) <= 3);
    let on: Vec<bool> = (0..w * h).map(|i| !open(a, i) && !open(b, i)).collect();
    let near = |i: usize| (0..5).all(|y| (0..5).all(|x| on[i + y * w + x - 2 * w - 2]));
    (0..w * h).map(|i| (2..w - 2).contains(&(i % w)) && (2..h - 2).contains(&(i / w)) && near(i)).collect()
}
