//! `HLRBRep_Algo`, `HLRAlgo_Projector` and `HLRBRep_HLRToShape`.

pub use inner::*;

#[cxx::bridge]
mod inner {
    unsafe extern "C++" {
        include!("opencascade-sys/include/hlr.hxx");

        type TopoDS_Shape = crate::topo_ds::TopoDS_Shape;

        /// A compound of [visible sharp edges, visible outlines], in the
        /// projector's 2D frame. `frame` is origin, normal, xdir.
        pub fn HLR_visible_outline(shape: &TopoDS_Shape, frame: &[f64]) -> Result<UniquePtr<TopoDS_Shape>>;

        /// A compound of [visible edges and outlines, visible smooth edges, hidden edges and outlines], laid out as
        /// `HLR_visible_outline` does.
        pub fn HLR_outline(shape: &TopoDS_Shape, frame: &[f64], hidden: bool) -> Result<UniquePtr<TopoDS_Shape>>;

        /// The same from the mesh of `shape`, which it makes, in straight pieces.
        pub fn HLR_outline_mesh(
            shape: &TopoDS_Shape,
            frame: &[f64],
            hidden: bool,
            deflection: f64,
            angle: f64,
        ) -> Result<UniquePtr<TopoDS_Shape>>;
    }
}
