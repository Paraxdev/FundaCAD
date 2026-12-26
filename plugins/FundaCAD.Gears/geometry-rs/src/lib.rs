//! Gears, belt pulleys and printed bearings as exact solids, built through the engine's generic kernel.

wit_bindgen::generate!({
    world: "plugin",
    path: "../../../crates/fundacad-geom/wit",
});

mod bearing;
#[path = "../../shared/bearing.rs"]
mod bearing_maths;
mod fields;
mod gear;
#[path = "../../shared/gear.rs"]
mod maths;
mod pulley;
#[path = "../../shared/pulley.rs"]
mod pulley_maths;
mod stand;

pub use fundacad::plugin::{feature, host, kernel};

struct Gears;

impl Guest for Gears {
    fn register() -> Registration {
        Registration {
            features: vec!["gear".into(), "beltPulley".into(), "printedBearing".into()],
            mesh_passes: vec![],
            exporters: vec![],
            shape_generators: vec![],
        }
    }

    fn run_feature(type_name: String) -> Result<(), String> {
        let f = fields::Fields::load()?;
        match type_name.as_str() {
            "gear" => gear::build(&f),
            "beltPulley" => pulley::build(&f),
            "printedBearing" => bearing::build(&f),
            other => Err(format!("unknown feature type: {other}")),
        }
    }

    fn resolve_pass(pass: String, _body: &Shape, _spec: String) -> Result<Vec<Claimed>, String> {
        Err(format!("no mesh pass {pass:?} here"))
    }

    fn displace(
        pass: String,
        _face: &Shape,
        _spec: String,
        _tag: String,
        _options: DisplaceOptions,
    ) -> Result<Mesh, String> {
        Err(format!("no mesh pass {pass:?} here"))
    }

    fn write_export(exporter: String, _bodies: Vec<ExportBody>, _options: String) -> Result<String, String> {
        Err(format!("no exporter {exporter:?} here"))
    }

    fn generate_shape(generator: String, _params: String) -> Result<Shape, String> {
        Err(format!("no shape generator {generator:?} here"))
    }
}

export!(Gears);
