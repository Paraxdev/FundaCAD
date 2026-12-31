//! The shape every material and environment preview shows: a turned ball cut in two by slots, a band of flat faces
//! between them, a wide dish with a pearl, a flat with rings and a foot. Drawn in FundaCAD,
//! `assets/preview/object.funda`, and turned into
//! `object.mesh` by `tools/preview-object/build.py`.

use fundacad_tracer::Mesh;
use std::io::Read;

static PACKED: &[u8] = include_bytes!("../../../assets/preview/object.mesh");
/// Positions are stored in steps of this many mm.
const STEP: f32 = 1.0 / 2048.0;

/// About the origin, 10 mm to every side, standing on z = -10.
pub fn mesh() -> Mesh {
    // A shape under trial, so the material sheet can show it without a rebuild.
    #[cfg(test)]
    if let Some(path) = std::env::var_os("PREVIEW_OBJECT") {
        return unpack(&std::fs::read(path).unwrap()).unwrap();
    }
    unpack(PACKED).expect("the shipped preview object")
}

fn unpack(packed: &[u8]) -> Option<Mesh> {
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(packed).read_to_end(&mut raw).ok()?;
    let mut rest = raw.as_slice();
    let mut count = || rest.split_off(..4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (vertices, triangles) = (count()?, count()?);
    let mut words = |n: usize| Some(rest.split_off(..n * 2)?.chunks_exact(2).map(|b| [b[0], b[1]]).collect::<Vec<_>>());
    let columns = words(vertices * 6)?;
    let indices = words(triangles * 3)?.into_iter().map(|b| u16::from_le_bytes(b).into()).collect();
    let row = |v: usize, first: usize, unit: f32| {
        [0, 1, 2].map(|k| f32::from(i16::from_le_bytes(columns[(first + k) * vertices + v])) * unit)
    };
    Some(Mesh {
        positions: (0..vertices).map(|v| row(v, 0, STEP)).collect(),
        normals: (0..vertices).map(|v| row(v, 3, 1.0 / 32767.0)).collect(),
        indices,
        faces: (rest.len() == triangles).then(|| rest.iter().map(|&f| f.into()).collect())?,
        ..Mesh::default()
    })
}
