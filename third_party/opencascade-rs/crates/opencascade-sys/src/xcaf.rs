pub use inner::*;

#[cxx::bridge]
mod inner {
    unsafe extern "C++" {
        include!("opencascade-sys/include/xcaf.hxx");

        type TopoDS_Shape = crate::topo_ds::TopoDS_Shape;
        type Message_ProgressRange = crate::message::Message_ProgressRange;

        type XcafStepWriter;
        pub fn xcaf_step_writer_new() -> Result<UniquePtr<XcafStepWriter>>;
        /// A negative `parent` adds a root. Returns the node index or -1.
        pub fn xcaf_step_writer_add(
            writer: Pin<&mut XcafStepWriter>,
            shape: &TopoDS_Shape,
            parent: i32,
            name: &str,
            has_color: bool,
            r: f64,
            g: f64,
            b: f64,
        ) -> Result<i32>;
        pub fn xcaf_step_writer_write(
            writer: Pin<&mut XcafStepWriter>,
            header_name: &str,
            path: &str,
        ) -> Result<()>;

        type StepAssembly;
        pub fn step_assembly_read(
            path: &str,
            codepage: i32,
            reading: &Message_ProgressRange,
            progress: &Message_ProgressRange,
        ) -> Result<UniquePtr<StepAssembly>>;
        pub fn iges_assembly_read(path: &str, progress: &Message_ProgressRange) -> Result<UniquePtr<StepAssembly>>;
        pub fn xbf_assembly_read(path: &str, progress: &Message_ProgressRange) -> Result<UniquePtr<StepAssembly>>;
        pub fn step_assembly_node_count(a: &StepAssembly) -> i32;
        pub fn step_assembly_node_names(a: &StepAssembly, i: i32) -> Result<Vec<u8>>;
        pub fn step_assembly_node_parent(a: &StepAssembly, i: i32) -> Result<i32>;
        pub fn step_assembly_node_color(a: &StepAssembly, i: i32) -> Result<i32>;
        pub fn step_assembly_leaf_count(a: &StepAssembly) -> i32;
        pub fn step_assembly_leaf_node(a: &StepAssembly, i: i32) -> Result<i32>;
        pub fn step_assembly_leaf_shape(a: &StepAssembly, i: i32) -> Result<UniquePtr<TopoDS_Shape>>;
        pub fn step_assembly_leaf_face_colors(a: &StepAssembly, i: i32) -> Result<Vec<i32>>;
        pub fn step_assembly_leaf_solid_color(a: &StepAssembly, i: i32) -> Result<i32>;
        pub fn step_assembly_root_count(a: &StepAssembly) -> i32;
        pub fn step_assembly_root_shape(a: &StepAssembly, i: i32) -> Result<UniquePtr<TopoDS_Shape>>;
        pub fn step_assembly_is_assembly(a: &StepAssembly) -> bool;
        pub fn step_assembly_ahead_planned(a: &StepAssembly) -> usize;
        pub fn step_assembly_ahead_kept(a: &StepAssembly) -> usize;
        /// Edges of `shape` more than `limit` from a face they bound, the widest gap in `widest[0]`.
        pub fn step_edges_away(shape: &TopoDS_Shape, limit: f64, widest: &mut [f64]) -> Result<i32>;
        pub fn step_widest_tolerance(shape: &TopoDS_Shape) -> Result<f64>;
        /// Seconds one imported solid may spend being healed, for every read after this.
        pub fn step_set_heal_budget(seconds: f64);
        pub fn step_assembly_note_count(a: &StepAssembly) -> i32;
        pub fn step_assembly_note_node(a: &StepAssembly, i: i32) -> Result<i32>;
        pub fn step_assembly_note_leaf(a: &StepAssembly, i: i32) -> Result<i32>;
        pub fn step_assembly_note_text(a: &StepAssembly, i: i32) -> Result<String>;
        pub fn step_assembly_leaf_product(a: &StepAssembly, i: i32) -> Result<String>;
        pub fn step_assembly_leaf_local(a: &StepAssembly, i: i32) -> Result<UniquePtr<TopoDS_Shape>>;
        pub fn step_assembly_leaf_place(
            a: &StepAssembly,
            i: i32,
            shape: &TopoDS_Shape,
        ) -> Result<UniquePtr<TopoDS_Shape>>;
    }
}
