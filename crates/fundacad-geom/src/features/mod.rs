//! Feature handlers, one module per family, each naming the Python it replaces.

pub mod axis_push;
pub mod blend;
pub(crate) mod boolean;
mod cleanup;
pub(crate) mod curve;
mod curve_bridge;
mod curve_cross;
mod datum;
mod datum_refs;
mod defeature;
mod emboss;
mod extent;
mod extrude;
mod face_anchor;
mod fill_surface;
mod freeform;
mod hole;
mod hollow;
pub mod import;
mod joint;
mod keep_blends;
mod lift_blends;
mod loft_sweep;
mod mechanism;
mod path;
pub mod pattern;
mod pattern_path;
mod pipe;
mod press_pull;
mod primitives;
pub mod regrow;
pub mod resize;
mod revolve;
mod rib;
pub mod sketch;
mod solid_ops;
mod split;
mod split_cutters;
mod sweep_turn;
pub mod text_on_face;
pub mod thin;
mod thread;
mod transform;

pub use boolean::combine;
pub use pattern::pattern_sources;

use fundacad_core::schema::Feature;

use crate::builder::{Ctx, FResult, Fail};

/// `_FEATURE_HANDLERS`, for the types this engine builds so far.
pub fn dispatch(ctx: &mut Ctx, f: &Feature) -> FResult {
    crate::bench::phase_named(f.type_name().unwrap_or("feature"), || handle(ctx, f))
}

fn handle(ctx: &mut Ctx, f: &Feature) -> FResult {
    match f {
        Feature::Box(b) => primitives::make_box(ctx, b),
        Feature::Cylinder(c) => primitives::cylinder(ctx, c),
        Feature::Sphere(s) => primitives::sphere(ctx, s),
        Feature::Cone(c) => primitives::cone(ctx, c),
        Feature::Torus(t) => primitives::torus(ctx, t),
        Feature::Move(m) => transform::move_bodies(ctx, m),
        Feature::Duplicate(m) => transform::duplicate(ctx, m),
        Feature::Scale(s) => transform::scale(ctx, s),
        Feature::Mirror(m) => transform::mirror(ctx, m),
        Feature::RemoveBody(r) => transform::remove_body(ctx, r),
        Feature::DatumPlane(d) => datum::datum_plane(ctx, d),
        Feature::DatumPoint(d) => datum_refs::datum_point(ctx, d),
        Feature::Joint(j) => joint::handle(ctx, j),
        Feature::Mechanism(m) => mechanism::handle(ctx, m),
        Feature::DatumAxis(d) => datum::datum_axis(ctx, d),
        Feature::Curve(c) => curve::handle(ctx, c),
        Feature::Sketch(s) => sketch::handle(ctx, s),
        Feature::Extrude(e) => extrude::handle(ctx, e),
        Feature::Revolve(r) => revolve::handle(ctx, r),
        Feature::Rib(r) => rib::handle(ctx, r),
        Feature::Boolean(b) => boolean::do_boolean(ctx, b),
        Feature::Hole(h) => hole::handle(ctx, h),
        Feature::Thread(t) => thread::handle(ctx, t),
        Feature::TextOnFace(t) => text_on_face::handle(ctx, t),
        Feature::Emboss(e) => text_on_face::emboss(ctx, e),
        Feature::FillSurface(f) => fill_surface::handle(ctx, f),
        Feature::Freeform(f) => freeform::handle(ctx, f),
        Feature::Fillet(b) => blend::fillet(ctx, b),
        Feature::Chamfer(b) => blend::chamfer(ctx, b),
        Feature::Loft(l) => loft_sweep::loft(ctx, l),
        Feature::Sweep(s) => loft_sweep::sweep(ctx, s),
        Feature::Pipe(p) => pipe::pipe(ctx, p),
        Feature::PatternRect(p) => pattern::pattern_rect(ctx, p),
        Feature::PatternLinear(p) => pattern::pattern_linear(ctx, p),
        Feature::PatternCircular(p) => pattern::pattern_circular(ctx, p),
        Feature::PatternPath(p) => pattern_path::pattern_path(ctx, p),
        Feature::Shell(s) => solid_ops::shell(ctx, s),
        Feature::Thicken(t) => solid_ops::thicken(ctx, t),
        Feature::Draft(d) => solid_ops::draft(ctx, d),
        Feature::PressPull(p) => press_pull::press_pull(ctx, p),
        Feature::OffsetFace(o) => press_pull::offset_face(ctx, o),
        Feature::DeleteFace(d) => defeature::delete_face(ctx, d),
        Feature::SimplifyMesh(s) => cleanup::simplify_mesh(ctx, s),
        Feature::CleanUp(c) => cleanup::clean_up(ctx, c),
        Feature::Split(s) => split::split(ctx, s),
        Feature::Separate(s) => split::separate(ctx, s),
        Feature::Imprint(i) => split::imprint(ctx, i),
        Feature::Import(i) => import::handle(ctx, i),
        other => Err(not_ported(other.type_name().unwrap_or("feature"))),
    }
}

/// The refusal a type without a Rust handler yet gets, which the differential
/// harness sorts apart from real failures by "not ported".
pub fn not_ported(what: &str) -> Fail {
    Fail::msg(format!("{what} is not ported to the Rust engine yet"))
}
