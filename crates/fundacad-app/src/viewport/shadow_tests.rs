use gpui_wgpu::wgpu::naga;

use crate::viewport::body_buffers::Piece;

fn validated(source: &str) -> naga::Module {
    let module = naga::front::wgsl::parse_str(source).expect("parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("validates");
    module
}

#[test]
fn the_bake_and_the_studio_shaders_validate() {
    validated(include_str!("shadow.wgsl"));
    validated(&crate::viewport::renderer::studio_source());
}

#[test]
fn the_studio_uniform_matches_the_shader_field_for_field() {
    use super::studio_look::StudioUniforms;
    use std::mem::offset_of;
    let module = validated(&crate::viewport::renderer::studio_source());
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
            (Some(n), naga::TypeInner::Struct { members, span }) if n == "Studio" => Some((members.clone(), *span)),
            _ => None,
        })
        .expect("studio.wgsl has Studio");
    let rust = [
        ("key_view_proj", offset_of!(StudioUniforms, key_view_proj)),
        ("contact_view_proj", offset_of!(StudioUniforms, contact_view_proj)),
        ("sh", offset_of!(StudioUniforms, sh)),
        ("key", offset_of!(StudioUniforms, key)),
        ("fill", offset_of!(StudioUniforms, fill)),
        ("floor", offset_of!(StudioUniforms, floor)),
        ("params", offset_of!(StudioUniforms, params)),
        ("catcher", offset_of!(StudioUniforms, catcher)),
        ("back", offset_of!(StudioUniforms, back)),
        ("lamp_count", offset_of!(StudioUniforms, lamp_count)),
        ("lamps", offset_of!(StudioUniforms, lamps)),
    ];
    let wgsl: Vec<_> = members.iter().map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize)).collect();
    assert_eq!(wgsl, rust.map(|(n, o)| (n.to_string(), o)).to_vec());
    assert_eq!(span as usize, std::mem::size_of::<StudioUniforms>());
}

#[test]
fn glass_tint_multiplies_and_glass_light_adds_leaving_alpha_alone() {
    use super::shadow::{GLASS_LIGHT, GLASS_TINT};
    use gpui_wgpu::wgpu::{BlendComponent, BlendFactor, BlendOperation, BlendState};
    let keep =
        BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add };
    let multiply =
        BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::Src, operation: BlendOperation::Add };
    let add =
        BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Add };
    assert_eq!(GLASS_TINT, BlendState { color: multiply, alpha: keep });
    assert_eq!(GLASS_LIGHT, BlendState { color: add, alpha: keep });
}

#[test]
fn the_studio_shader_has_the_refracting_glass_and_both_fallback_passes() {
    let module = validated(&crate::viewport::renderer::studio_source());
    let names: Vec<&str> = module.entry_points.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"fs_studio_glass_tint"), "{names:?}");
    assert!(names.contains(&"fs_studio_glass_light"), "{names:?}");
    assert!(names.contains(&"fs_studio_glass"), "{names:?}");
    assert!(names.contains(&"fs_glass_walk"), "{names:?}");
}

#[test]
fn the_env_map_uploads_only_once_the_room_has_baked() {
    use super::shadow::{env_step, EnvStep};
    use crate::viewport::trace::rooms::Room;
    let cases = [
        env_step(None, Room::Warm, false),
        env_step(None, Room::Warm, true),
        env_step(Some(Room::Softbox), Room::Warm, false),
        env_step(Some(Room::Softbox), Room::Warm, true),
        env_step(Some(Room::Warm), Room::Warm, true),
        env_step(Some(Room::Warm), Room::Warm, false),
    ];
    assert_eq!(cases, [EnvStep::Wait, EnvStep::Upload, EnvStep::Wait, EnvStep::Upload, EnvStep::Keep, EnvStep::Keep]);
}

#[test]
fn the_shader_reflects_the_sh_room_until_the_map_lands() {
    let s = include_str!("studio.wgsl").replace("\r\n", "\n");
    let body = &s[s.find("fn env_light").expect("env_light")..];
    let guard = body.find("if (studio.lamp_count.y < 0.5) {\n    return sh_light(d);").expect("SH fallback");
    assert!(guard < body.find("textureSampleLevel").expect("map read"));
}

#[test]
fn a_turned_panorama_keeps_its_old_map_while_the_new_one_bakes() {
    use super::panorama::PanoLook;
    use super::shadow::env_stands_in;
    use super::trace::rooms::Room;
    let p = PanoLook { id: 7, turn: 0.0, exposure: 0.0 };
    let turned = PanoLook { turn: 90.0, ..p };
    let other = PanoLook { id: 8, ..p };
    assert!(env_stands_in(Some((Room::Studio, Some(p))), (Room::Studio, Some(turned))));
    assert!(!env_stands_in(Some((Room::Studio, Some(p))), (Room::Studio, Some(other))));
    assert!(!env_stands_in(Some((Room::Studio, None)), (Room::Studio, Some(p))));
    assert!(!env_stands_in(Some((Room::Studio, Some(p))), (Room::Studio, None)));
    assert!(!env_stands_in(None, (Room::Warm, None)));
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

/// Builds the studio on a real device and draws a frame lit by lamps that cast, the cube faces of a point inside
/// the model, a sun and a spot, on each backend the app asks for.
#[test]
#[ignore = "needs a GPU"]
fn lamp_shadows_bake_and_draw_on_a_real_device() {
    use super::lights::{Kind, Light};
    use super::scene::Vertex;
    use super::shadow::{Caster, Scene, StudioGpu, Targets};
    use super::studio_look::StudioLook;
    use super::trace::rooms::Room;
    use gpui_wgpu::wgpu;
    use gpui_wgpu::wgpu::util::DeviceExt;
    let mut ran = 0;
    for backends in [wgpu::Backends::VULKAN, wgpu::Backends::GL] {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);
        let Ok(adapter) = now(instance.request_adapter(&Default::default())) else { continue };
        let (device, queue) = now(adapter.request_device(&Default::default())).expect("device");
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let uniform = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let main =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[uniform] });
        let body = crate::viewport::renderer::body_layout(&device);
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let depth = wgpu::TextureFormat::Depth24PlusStencil8;
        let float = super::shadow::float_targets(&adapter);
        let mut studio = StudioGpu::new(&device, &queue, &main, &body, Targets { format, depth, samples: 4, float });
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for (lo, hi) in [
            (glam::Vec3::new(-10.0, -10.0, 0.0), glam::Vec3::new(10.0, 10.0, 4.0)),
            (glam::Vec3::new(-3.0, -3.0, 8.0), glam::Vec3::new(3.0, 3.0, 12.0)),
        ] {
            let base = vertices.len() as u32;
            for i in 0..8 {
                let p = [
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                ];
                vertices.push(Vertex { position: p, normal: [0.0, 0.0, 1.0], face: 0, lift: 0.0, uv: [1e30; 2] });
            }
            for q in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] {
                indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|k| base + k));
            }
        }
        let init = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage })
        };
        let vb = init(bytemuck::cast_slice(&vertices), wgpu::BufferUsages::VERTEX);
        let ib = init(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX);
        let n = vertices.len();
        let mask = init(&vec![0u8; n * 4], wgpu::BufferUsages::VERTEX);
        let selected = init(&vec![0u8; n * 8], wgpu::BufferUsages::VERTEX);
        let (shape, order) = (Piece::whole(vb.clone()), Piece::whole(ib.clone()));
        let casters = [Caster {
            vertices: &shape,
            indices: &order,
            first: 0,
            count: indices.len() as u32,
            glass: false,
            at: glam::Vec3::ZERO,
        }];
        let mut inside = Light::new(Kind::Point, "p", "p");
        inside.position = [0.0, 0.0, 6.0];
        inside.radius = 1.0;
        let mut sun = Light::new(Kind::Sun, "s", "s");
        sun.direction = [0.3, 0.2, -1.0];
        let mut spot = Light::new(Kind::Spot, "t", "t");
        spot.position = [40.0, -40.0, 60.0];
        spot.direction = [-0.5, 0.5, -0.7];
        spot.spot_angle = 60.0;
        let lights = [inside, sun, spot];
        let look = StudioLook {
            room: Room::Studio,
            pano: None,
            turn: 0.0,
            behind: false,
            key: [0.4, -0.6, 1.0],
            shadows: true,
            floor: true,
            placed: None,
            bloom: 0.0,
            refraction: Default::default(),
            rich: true,
        };
        let bounds = Some((glam::Vec3::new(-10.0, -10.0, 0.0), glam::Vec3::new(10.0, 10.0, 12.0)));
        let scene = Scene { lights: &lights, background: [0.0; 4], casters: 1, emitters: &[] };
        assert!(studio.prepare(&device, &queue, look, bounds, 1, &casters, f32::MAX, &scene));
        let main_buf = init(&[0u8; 1024], wgpu::BufferUsages::UNIFORM);
        let body_buf = init(&vec![0u8; 16384], wgpu::BufferUsages::UNIFORM);
        let main_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &main,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: main_buf.as_entire_binding() }],
        });
        let edge_rows = crate::viewport::edge_rows::EdgeRows::new(&device);
        let graph_rows = crate::viewport::renderer::graph_rows(&device, 1);
        let body_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &body,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: body_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(edge_rows.view()) },
                wgpu::BindGroupEntry { binding: 2, resource: graph_rows.as_entire_binding() },
            ],
        });
        let target = |format, samples| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let (colour, zbuf) = (target(format, 4), target(depth, 4));
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &colour,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &zbuf,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &main_group, &[]);
            pass.set_bind_group(1, &body_group, &[0]);
            pass.set_bind_group(2, studio.light(), &[]);
            pass.set_pipeline(studio.bodies());
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_vertex_buffer(1, mask.slice(..));
            pass.set_vertex_buffer(2, selected.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
            studio.draw_floor(&mut pass);
        }
        queue.submit(Some(encoder.finish()));
        // Moved only in colour, the maps stay as baked; a lamp turned off frees them.
        let mut tinted = lights.clone();
        tinted[0].color = 0xff8000;
        let again = Scene { lights: &tinted, ..scene };
        studio.prepare(&device, &queue, look, bounds, 1, &casters, f32::MAX, &again);
        let none = Scene { lights: &[], ..scene };
        studio.prepare(&device, &queue, look, bounds, 1, &casters, f32::MAX, &none);
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let error = now(scope.pop());
        assert!(error.is_none(), "{:?}: {error:?}", adapter.get_info().backend);
        eprintln!("lamp shadows drew on {:?} {}", adapter.get_info().backend, adapter.get_info().name);
        ran += 1;
    }
    assert!(ran > 0, "no adapter");
}
