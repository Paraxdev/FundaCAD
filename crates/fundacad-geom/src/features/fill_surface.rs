//! A planar face over one picked loop. Its source stays in the document unchanged.

use fundacad_core::schema::FillSurface;
use opencascade::primitives::Shape;

use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, Kind, ShapeType};
use crate::select::{group_by_body, Resolver};

const PERIMETER: &str = "Planar Patch: select one closed loop without gaps or branches.";
const PLANE: &str = "Planar Patch: select a loop that lies in one plane and does not cross itself.";
const PICKS: &str = "Planar Patch: reselect the boundary edges on one body, picking each edge once.";

pub fn handle(ctx: &mut Ctx, f: &FillSurface) -> FResult {
    let groups = group_by_body(ctx, &f.edges, "Planar Patch")?;
    let [(body, picks)] = groups.as_slice() else {
        return Err(Fail::msg(PICKS));
    };
    // Each entry must resolve to one distinct edge. A lost or ambiguous reference
    // must not quietly turn a different perimeter into a patch.
    if picks.iter().any(|s| s.kind() != Some("edge") || !matches!(s.by(), Some("match" | "nearest"))) {
        return Err(Fail::msg(PICKS));
    }
    let before = ctx.diagnostics.len();
    let edges =
        Resolver::new(Some(&mut ctx.diagnostics), Some(&f.id)).edge_selectors(ctx.bodies[*body].shape(), &f.edges)?;
    if edges.len() != picks.len() || ctx.diagnostics[before..].iter().any(|d| d["lossy"] == true) {
        return Err(Fail::msg(PICKS));
    }

    let face = patch(&edges)?;
    ctx.new_body(face, Some("Planar Patch".into()), None);
    Ok(())
}

fn patch(edges: &[Shape]) -> FResult<Shape> {
    // Connecting edges and building p-curves can change vertex tolerances.
    // Copy together to retain shared vertices, including a full circle's seam.
    let boundary = kernel::copy_topology(&kernel::compound(edges))?;
    let copies = kernel::children(&boundary);
    let wires = kernel::wires_from_edges(&copies, 1e-7).map_err(|_| Fail::msg(PERIMETER))?;
    let [wire] = wires.as_slice() else {
        return Err(Fail::msg(PERIMETER));
    };
    // A connected closed wire with a repeated junction has fewer vertices
    // than edges. A single closed circle has one of each.
    if !kernel::wire_closed(wire)
        || kernel::count(wire, Kind::Edge) != edges.len()
        || kernel::count(wire, Kind::Vertex) != edges.len()
    {
        return Err(Fail::msg(PERIMETER));
    }
    if crate::cancel::requested() {
        return Err(Fail::msg("cancelled"));
    }
    let face = kernel::face_from_wire(wire).map_err(|_| Fail::msg(PLANE))?;
    if kernel::shape_type(&face) != Some(ShapeType::Face)
        || kernel::count(&face, Kind::Wire) != 1
        || kernel::count(&face, Kind::Edge) != edges.len()
        || !face.is_valid().unwrap_or(false)
    {
        return Err(Fail::msg(PLANE));
    }
    let area = face.surface_area();
    if !area.is_finite() || area <= 1e-14 {
        return Err(Fail::msg(PLANE));
    }
    Ok(face)
}
