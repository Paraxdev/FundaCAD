use gpui_wgpu::wgpu::naga;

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
    validated(&format!("{}\n{}", include_str!("shader.wgsl"), include_str!("studio.wgsl")));
}

#[test]
fn the_studio_uniform_matches_the_shader_field_for_field() {
    use super::studio_look::StudioUniforms;
    use std::mem::offset_of;
    let module = validated(&format!("{}\n{}", include_str!("shader.wgsl"), include_str!("studio.wgsl")));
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
    let module = validated(&format!("{}\n{}", include_str!("shader.wgsl"), include_str!("studio.wgsl")));
    let names: Vec<&str> = module.entry_points.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"fs_studio_glass_tint"), "{names:?}");
    assert!(names.contains(&"fs_studio_glass_light"), "{names:?}");
    assert!(names.contains(&"fs_studio_glass"), "{names:?}");
    assert!(names.contains(&"fs_glass_back"), "{names:?}");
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
