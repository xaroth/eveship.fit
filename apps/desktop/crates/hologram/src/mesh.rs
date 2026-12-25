use std::io::Read;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

const NORMAL_STEPS: f32 = 63.0;
const UV_STEPS: f32 = 1024.0;

#[derive(Deserialize)]
struct Header {
    centre: [f32; 3],
    size: f32,
    radius: f32,
    origin: [f32; 3],
    /// In metres, of a step of a position.
    step: f32,
    positions: usize,
    vertices: usize,
    parts: Vec<Part>,
}

#[derive(Deserialize)]
struct Part {
    triangles: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
}

/// The mesh of a hull.
pub struct Mesh {
    /// What the camera looks at.
    pub(crate) centre: [f32; 3],
    /// In metres, the mean radius of the ellipsoid around the hull; the scene is measured in it.
    pub(crate) size: f32,
    /// How far the hull reaches from the centre, in metres.
    pub(crate) radius: f32,
    /// How low the hull reaches, in metres.
    pub(crate) lowest: f32,
    /// How many triangles in a row use each normal map.
    pub(crate) parts: Vec<u32>,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
}

impl Mesh {
    /// Reads a `.hull` file, which `pipeline/pack.ts` of the package packs.
    pub fn read(packed: &[u8]) -> Result<Self> {
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(packed).read_to_end(&mut bytes)?;
        let (length, rest) = bytes.split_first_chunk().context("the mesh has no header")?;
        let (header, values) =
            rest.split_at_checked(u32::from_le_bytes(*length) as usize).context("the header is cut off")?;
        let header: Header = serde_json::from_slice(header)?;

        let corners = header.parts.iter().map(|part| part.triangles as usize * 3).sum();
        let expected = corners + header.vertices + 3 * header.positions + 4 * header.vertices;
        ensure!(values.len() == expected * 2, "the mesh has the wrong length");
        // The low bytes of all values come first, and then the high ones.
        let (low, high) = values.split_at(expected);
        let mut values = low.iter().zip(high).map(|(&low, &high)| u32::from(u16::from_le_bytes([low, high])));

        let indices = references(&mut values, corners);
        let position_of = references(&mut values, header.vertices);
        let positions = [(); 3].map(|()| column(&mut values, header.positions));
        let [normal_x, normal_y, u, v] = [(); 4].map(|()| column(&mut values, header.vertices));
        ensure!(indices.iter().all(|&index| (index as usize) < header.vertices), "a triangle has no vertex");
        ensure!(position_of.iter().all(|&index| (index as usize) < header.positions), "a vertex has no position");

        let vertices = position_of
            .iter()
            .enumerate()
            .map(|(index, &position)| Vertex {
                position: std::array::from_fn(|axis| {
                    header.origin[axis] + positions[axis][position as usize] as f32 * header.step
                }),
                normal: unfold(normal_x[index], normal_y[index]),
                uv: [u[index] as f32 / UV_STEPS, v[index] as f32 / UV_STEPS],
            })
            .collect();
        Ok(Self {
            centre: header.centre,
            size: header.size,
            radius: header.radius,
            lowest: header.origin[1],
            parts: header.parts.iter().map(|part| part.triangles).collect(),
            vertices,
            indices,
        })
    }
}

/// Each is how far back an earlier value is, or 0 for the next new one.
fn references(values: &mut impl Iterator<Item = u32>, length: usize) -> Vec<u32> {
    let mut seen = 0u32;
    values
        .take(length)
        .map(|back| {
            if back == 0 {
                seen += 1;
                seen - 1
            } else {
                // Wraps to an index that does not exist when the file is damaged.
                seen.wrapping_sub(back)
            }
        })
        .collect()
}

/// Each is the difference with the value before, with its sign in the lowest bit.
fn column(values: &mut impl Iterator<Item = u32>, length: usize) -> Vec<i32> {
    let mut value = 0i32;
    values
        .take(length)
        .map(|difference| {
            let half = (difference >> 1) as i32;
            value = value.wrapping_add(if difference & 1 == 1 { -half - 1 } else { half });
            value
        })
        .collect()
}

/// A direction from where it is on an unfolded octahedron.
fn unfold(column: i32, row: i32) -> [f32; 3] {
    let x = column as f32 / NORMAL_STEPS * 2.0 - 1.0;
    let y = row as f32 / NORMAL_STEPS * 2.0 - 1.0;
    let z = 1.0 - x.abs() - y.abs();
    if z >= 0.0 {
        return [x, y, z];
    }
    let sign = |value: f32| if value < 0.0 { -1.0 } else { 1.0 };
    [(1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y), z]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_references_and_differences() {
        assert_eq!(references(&mut [0, 0, 0, 1, 3, 0].into_iter(), 6), [0, 1, 2, 2, 0, 3]);
        assert_eq!(column(&mut [4, 1, 3, 0].into_iter(), 4), [2, 1, -1, -1]);
    }

    #[test]
    fn refuses_a_damaged_file() {
        assert!(Mesh::read(b"not gzip").is_err());
    }
}
