//! The kinds of surface a material can be, each a few settings of the one Material node.

#[cfg(test)]
#[path = "material_kinds_tests.rs"]
mod tests;

use serde_json::Value;

use super::material::{self, number, Doc, Field, Finish};

pub struct Kind {
    pub key: &'static str,
    /// What a new material of this kind starts with.
    pub color: u32,
    fields: &'static [(Field, f32)],
    /// How far each of red, green and blue goes under the surface.
    radius: Option<[f64; 3]>,
}

const fn kind(key: &'static str, color: u32, fields: &'static [(Field, f32)]) -> Kind {
    Kind { key, color, fields, radius: None }
}

pub const KINDS: [Kind; 10] = [
    kind("plastic", 0xd9dce0, &[(Field::Metallic, 0.0), (Field::Roughness, 0.45)]),
    kind("metal", 0xc4c7cb, &[(Field::Metallic, 1.0), (Field::Roughness, 0.3)]),
    kind("brushed", 0xc4c7cb, &[(Field::Metallic, 1.0), (Field::Roughness, 0.35), (Field::Anisotropy, 0.8)]),
    kind(
        "coated",
        0x1f4fa3,
        &[(Field::Metallic, 0.5), (Field::Roughness, 0.4), (Field::Coat, 1.0), (Field::CoatRoughness, 0.03)],
    ),
    kind("glass", 0xffffff, &[(Field::Metallic, 0.0), (Field::Roughness, 0.02), (Field::Transmission, 1.0)]),
    Kind {
        key: "soft",
        color: 0xf1e4c6,
        fields: &[
            (Field::Metallic, 0.0),
            (Field::Roughness, 0.45),
            (Field::Subsurface, 1.0),
            (Field::SubsurfaceScale, 2.0),
        ],
        radius: Some([1.0, 0.7, 0.4]),
    },
    kind(
        "fabric",
        0x7a2f3b,
        &[(Field::Metallic, 0.0), (Field::Roughness, 0.95), (Field::Sheen, 1.0), (Field::SheenRoughness, 0.35)],
    ),
    kind(
        "clay",
        0xb9674a,
        &[(Field::Metallic, 0.0), (Field::Roughness, 0.95), (Field::DiffuseRoughness, 1.0), (Field::Specular, 0.4)],
    ),
    kind("pearl", 0x5c6470, &[(Field::Metallic, 0.8), (Field::Roughness, 0.2), (Field::Film, 420.0)]),
    kind("light", 0xfff1d6, &[(Field::Metallic, 0.0), (Field::Emission, 0.5)]),
];

/// What tells one kind from another. The rest, like the refraction or a tint, stays when the kind changes.
const SETS: [Field; 15] = [
    Field::Metallic,
    Field::Roughness,
    Field::Transmission,
    Field::Subsurface,
    Field::SubsurfaceScale,
    Field::SubsurfaceDirection,
    Field::Emission,
    Field::Coat,
    Field::CoatRoughness,
    Field::Film,
    Field::DiffuseRoughness,
    Field::Specular,
    Field::Anisotropy,
    Field::Sheen,
    Field::SheenRoughness,
];

pub fn by_key(key: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.key == key)
}

/// What `f` reads as, by what shows the most.
pub fn kind_of(f: &Finish) -> &'static Kind {
    let key = if f.emission_strength > 0.0 {
        "light"
    } else if f.transmission_weight >= 0.5 {
        "glass"
    } else if f.subsurface_weight >= 0.5 {
        "soft"
    } else if f.film_thickness > 0.0 {
        "pearl"
    } else if f.sheen_weight >= 0.5 {
        "fabric"
    } else if f.coat_weight >= 0.5 {
        "coated"
    } else if f.metallic >= 0.5 {
        if f.anisotropy > 0.0 {
            "brushed"
        } else {
            "metal"
        }
    } else if f.diffuse_roughness >= 0.5 {
        "clay"
    } else {
        "plastic"
    };
    by_key(key).expect("every kind named here is one of KINDS")
}

/// Turns the material into `kind` and keeps its color, its name and its nodes.
pub fn set_kind(doc: &mut Doc, material: &str, kind: &Kind) -> Result<(), String> {
    for field in SETS {
        let v = kind.fields.iter().find(|(f, _)| *f == field).map_or(field.default(), |(_, v)| *v);
        material::set_field(doc, material, field, v)?;
    }
    let radius = kind.radius.map(|r| Value::Array(r.map(number).to_vec()));
    material::set_key(doc, material, material::Colour::Scatter.key(), radius)
}

/// The entry a new material of this kind starts from.
pub fn seed(kind: &Kind) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("color".into(), format!("#{:06x}", kind.color).into());
    for (f, v) in kind.fields.iter().filter(|(f, v)| *v != f.default()) {
        m.insert(f.key().into(), number((f64::from(*v) * 100.0).round() / 100.0));
    }
    if let Some(r) = kind.radius {
        m.insert(material::Colour::Scatter.key().into(), Value::Array(r.map(number).to_vec()));
    }
    Value::Object(m)
}
