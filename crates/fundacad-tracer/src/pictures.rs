//! The pictures of material graphs packed for the GPU: one array texture holds every picture with its smaller copies,
//! since a material picks its pictures while it is shaded and the studio pass has a single texture slot to spare.
//! picture.wgsl reads the layout. The first rows of the first layer are a table, four texels a picture by its number.

use std::sync::Arc;

#[cfg(test)]
#[path = "pictures_tests.rs"]
mod tests;

/// The longest side of a layer, and so of a picture.
pub const SIDE: u32 = 4096;
/// Four full layers are 256 MB.
pub const LAYERS: u32 = 4;

/// One size of a picture, four bytes a pixel, the top row first.
#[derive(Clone, PartialEq, Eq)]
pub struct Level {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// A picture and its smaller copies, each half the last rounded down, to one pixel.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub levels: Vec<Level>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let l = self.levels.first();
        write!(f, "Picture({}x{})", l.map_or(0, |l| l.width), l.map_or(0, |l| l.height))
    }
}

#[derive(Clone, Debug)]
struct Part {
    at: [u32; 3],
    picture: Arc<Picture>,
    level: usize,
}

/// Where everything goes. `key` names the content, so a renderer uploads a set once.
#[derive(Clone, Debug, Default)]
pub struct Atlas {
    pub key: u64,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    table: Vec<[u8; 4]>,
    parts: Vec<Part>,
    /// The numbers of the pictures shown smaller than given, as they did not all fit.
    pub shrunk: Vec<u32>,
}

fn pair(a: u32, b: u32) -> [u8; 4] {
    let [a0, a1, ..] = a.to_le_bytes();
    let [b0, b1, ..] = b.to_le_bytes();
    [a0, a1, b0, b1]
}

/// Where level `l`, past the first, lies in its picture's tail, as picture.wgsl works it out.
fn tail_at(size: [u32; 2], l: u32) -> [u32; 2] {
    let at = |k: usize, s: u32| (size[k] >> s).max(1);
    match l {
        1 => [0, 0],
        2 => [0, at(1, 1)],
        _ => [at(0, 2), at(1, 1) + at(1, 2) - (at(1, 2) >> (l - 3)) + l - 3],
    }
}

/// The room the smaller copies take.
fn tail_size(size: [u32; 2], levels: u32) -> [u32; 2] {
    (1..levels).fold([0, 0], |[w, h], l| {
        let at = tail_at(size, l);
        [w.max(at[0] + (size[0] >> l).max(1)), h.max(at[1] + (size[1] >> l).max(1))]
    })
}

/// Shelves, the tallest blocks first. The spot of each block and the height and layers used, None when the layers run
/// out.
fn shelves(blocks: &[[u32; 2]], width: u32, table: u32) -> Option<(Vec<[u32; 3]>, u32, u32)> {
    let mut order: Vec<usize> = (0..blocks.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse((blocks[*i][1], blocks[*i][0])));
    let mut at = vec![[0; 3]; blocks.len()];
    let (mut x, mut y, mut tall, mut layer, mut used) = (0, table, 0, 0, table);
    for i in order {
        let [w, h] = blocks[i];
        if w > width || h > SIDE {
            return None;
        }
        if x + w > width {
            (x, y, tall) = (0, y + tall, 0);
        }
        if y + h > SIDE {
            (x, y, tall, layer) = (0, 0, 0, layer + 1);
        }
        at[i] = [x, y, layer];
        x += w;
        tall = tall.max(h);
        used = used.max(y + h);
    }
    (layer < LAYERS).then_some((at, used, layer + 1))
}

/// Packs each picture under its number, 1 and up. When they do not fit the largest go in at half their size.
pub fn pack(pictures: &[(u32, Arc<Picture>)]) -> Atlas {
    use std::hash::{Hash, Hasher};
    let list: Vec<&(u32, Arc<Picture>)> = pictures.iter().filter(|p| p.0 > 0 && !p.1.levels.is_empty()).collect();
    let count = list.iter().map(|p| p.0).max().unwrap_or(0);
    let mut skip: Vec<usize> =
        list.iter().map(|(_, p)| p.levels.iter().take_while(|l| l.width > SIDE || l.height > SIDE).count()).collect();
    let size = |k: usize, skip: &[usize]| {
        let l = &list[k].1.levels[skip[k]];
        [l.width, l.height]
    };
    let (spots, width, height, layers) = loop {
        let blocks: Vec<[u32; 2]> = (0..list.len())
            .flat_map(|k| {
                let s = size(k, &skip);
                [s, tail_size(s, (list[k].1.levels.len() - skip[k]) as u32)]
            })
            .collect();
        let best = (8..=SIDE.ilog2())
            .filter_map(|e| {
                let width = 1 << e;
                let (at, h, layers) = shelves(&blocks, width, ((count + 1) * 4).div_ceil(width))?;
                Some((at, width, if layers > 1 { SIDE } else { h }, layers))
            })
            .min_by_key(|b| u64::from(b.1) * u64::from(b.2) * u64::from(b.3));
        if let Some(b) = best {
            break b;
        }
        let k = (0..list.len())
            .filter(|k| skip[*k] + 1 < list[*k].1.levels.len())
            .max_by_key(|k| size(*k, &skip).iter().map(|s| u64::from(*s)).product::<u64>());
        let Some(k) = k else { return Atlas::default() };
        skip[k] += 1;
    };
    let mut table = vec![[0; 4]; (((count + 1) * 4).div_ceil(width) * width) as usize];
    table[0] = pair(count, 0);
    let (mut parts, mut h) = (vec![], std::hash::DefaultHasher::new());
    for (k, (id, p)) in list.iter().enumerate() {
        let (base, tail) = (spots[2 * k], spots[2 * k + 1]);
        let s = size(k, &skip);
        let levels = (p.levels.len() - skip[k]) as u32;
        let row =
            [pair(base[0], base[1]), pair(s[0], s[1]), pair(tail[0], tail[1]), pair(base[2] + 256 * tail[2], levels)];
        let at = *id as usize * 4;
        table[at..at + 4].copy_from_slice(&row);
        for l in 0..levels {
            let o = if l == 0 {
                base
            } else {
                tail_at(s, l)
                    .into_iter()
                    .chain([0])
                    .zip(tail)
                    .map(|(a, b)| a + b)
                    .collect::<Vec<_>>()
                    .try_into()
                    .expect("three")
            };
            parts.push(Part { at: o, picture: p.clone(), level: skip[k] + l as usize });
        }
        (id, Arc::as_ptr(p) as usize, skip[k]).hash(&mut h);
    }
    let shrunk = list.iter().zip(&skip).filter(|(_, s)| **s > 0).map(|(p, _)| p.0).collect();
    Atlas { key: h.finish().max(1), width, height, layers, table, parts, shrunk }
}

/// The atlas on a device, a single empty texel for none.
pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, atlas: &Atlas) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: atlas.width.max(1),
        height: atlas.height.max(1),
        depth_or_array_layers: atlas.layers.max(1),
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("material pictures"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let write = |[x, y, z]: [u32; 3], w: u32, h: u32, data: &[u8]| {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z },
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    };
    if atlas.table.is_empty() {
        write([0; 3], 1, 1, &[0; 4]);
    } else {
        write([0; 3], atlas.width, atlas.table.len() as u32 / atlas.width, atlas.table.as_flattened());
    }
    for p in &atlas.parts {
        let l = &p.picture.levels[p.level];
        write(p.at, l.width, l.height, &l.data);
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
