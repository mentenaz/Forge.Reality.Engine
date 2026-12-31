// SPDX-License-Identifier: GPL-3.0-or-later
//! The shape of one brick, and of the floor it lies on.

/// Half its length, height and depth; a unit is about ten centimetres.
pub const HALF: [f32; 3] = [1.075, 0.325, 0.5125];
/// Squares along each of them.
const SQUARES: [usize; 3] = [320, 100, 156];
/// How far the floor lies below the brick's middle.
pub const FLOOR: f32 = -0.352;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// How deep in a hollow it lies.
    pub hollow: f32,
    /// 0 for the brick, 1 for the floor.
    pub stuff: f32,
}

pub struct Model {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// The brick: a plain block, or with the shape a real one has.
pub fn brick(shaped: bool) -> Model {
    let mut model = Model {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for axis in 0..3 {
        let [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
        let squares = |along: usize| if shaped { SQUARES[along] } else { 1 };
        let [columns, rows] = [squares(u), squares(v)];
        for side in [-1.0_f32, 1.0] {
            let first = model.vertices.len() as u32;
            for row in 0..=rows {
                for column in 0..=columns {
                    // Taken the same way from both faces that meet at an
                    // edge, so that no crack opens between them.
                    let mut on_box = [0.0; 3];
                    on_box[axis] = side * HALF[axis];
                    on_box[u] = HALF[u] * (2.0 * column as f32 / columns as f32 - 1.0);
                    on_box[v] = HALF[v] * (2.0 * row as f32 / rows as f32 - 1.0);
                    let mut flat = [0.0; 3];
                    flat[axis] = side;
                    model.vertices.push(if shaped {
                        let (position, hollow) = surface(on_box);
                        Vertex {
                            position,
                            normal: facing(on_box, u, v, side),
                            hollow,
                            stuff: 0.0,
                        }
                    } else {
                        Vertex {
                            position: on_box,
                            normal: flat,
                            hollow: 0.0,
                            stuff: 0.0,
                        }
                    });
                }
            }
            let across = columns as u32 + 1;
            for row in 0..rows as u32 {
                for column in 0..columns as u32 {
                    let a = first + row * across + column;
                    let b = a + across;
                    model
                        .indices
                        .extend([a, a + 1, b + 1, a, b + 1, b].iter().copied());
                }
            }
        }
    }
    floor(&mut model);
    model
}

fn floor(model: &mut Model) {
    let first = model.vertices.len() as u32;
    for [x, z] in [[-9.0, -9.0], [9.0, -9.0], [9.0, 9.0], [-9.0, 9.0]] {
        model.vertices.push(Vertex {
            position: [x, FLOOR, z],
            normal: [0.0, 1.0, 0.0],
            hollow: 0.0,
            stuff: 1.0,
        });
    }
    model
        .indices
        .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
}

/// Where the brick's skin lies for a point of the plain block, and how deep
/// in a hollow that is. It depends on the point alone.
fn surface(on_box: [f32; 3]) -> ([f32; 3], f32) {
    let q = on_box;
    // Edges are worn round, some more than others.
    let round = 0.018 + 0.022 * noise(q, 2.7, 1);
    let core: [f32; 3] = std::array::from_fn(|i| q[i].clamp(round - HALF[i], HALF[i] - round));
    let out = unit(std::array::from_fn(|i| q[i] - core[i]));
    // Pieces are lost and faces bulge along a direction that turns gently
    // over the edges, so that the skin never folds over itself.
    const SOFT: f32 = 0.3;
    let gentle = unit(std::array::from_fn(|i| {
        q[i] - q[i].clamp(SOFT - HALF[i], HALF[i] - SOFT)
    }));
    // How near the nearest edge and corner are.
    let mut inward: [f32; 3] = std::array::from_fn(|i| HALF[i] - q[i].abs());
    inward.sort_by(f32::total_cmp);
    let edge = 1.0 - smooth(0.0, 0.22, inward[1]);
    let corner = 1.0 - smooth(0.0, 0.32, inward[2]);
    // Pieces knocked off edges and corners, broken rather than rounded.
    let broken = smooth(0.5, 0.72, fbm(q, 3.2, 2));
    let chips = broken * (0.035 * edge + 0.045 * corner) * (0.85 + 0.3 * noise(q, 9.0, 3));
    // The faces are never flat: dragged, bulged and grainy.
    let uneven = (fbm(q, 1.6, 4) - 0.5) * 0.028
        + (fbm(q, 6.5, 5) - 0.5) * 0.011
        + (noise(q, 24.0, 6) - 0.5) * 0.004;
    // Holes where grit fell out, and drag marks across the bed.
    let holes = smooth(0.77, 0.9, noise(q, 13.0, 7)) * 0.018;
    let dragged = smooth(0.6, 0.8, noise([q[0] * 0.3, q[1] * 2.0, q[2]], 9.0, 8)) * 0.008;
    let by = uneven - chips - holes - dragged;
    let position = std::array::from_fn(|i| core[i] + out[i] * round + gentle[i] * by);
    (position, chips * 0.6 + holes + (-uneven).max(0.0))
}

/// Which way the skin faces there, from how it runs along the face, whose two
/// directions turn toward `side` of the third. A broken edge may well face
/// away from the face it is part of.
fn facing(on_box: [f32; 3], u: usize, v: usize, side: f32) -> [f32; 3] {
    const STEP: f32 = 0.004;
    let along = |axis: usize| {
        let at = |by: f32| {
            let mut point = on_box;
            point[axis] += by;
            surface(point).0
        };
        let (ahead, behind) = (at(STEP), at(-STEP));
        std::array::from_fn::<f32, 3, _>(|i| ahead[i] - behind[i])
    };
    let (a, b) = (along(u), along(v));
    unit([
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ])
    .map(|n| n * side)
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1.0e-9);
    v.map(|x| x / length)
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn chance([x, y, z]: [i32; 3], seed: i32) -> f32 {
    let mut n = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(z.wrapping_mul(1_440_662_683))
        .wrapping_add(seed.wrapping_mul(1_274_126_177));
    n = (n ^ (n >> 13)).wrapping_mul(1_103_515_245);
    ((n ^ (n >> 16)) & 0xffff) as f32 / 65535.0
}

/// Smooth noise from 0 to 1, `scale` lumps to a unit.
fn noise(at: [f32; 3], scale: f32, seed: i32) -> f32 {
    let p = at.map(|value| value * scale);
    let cell = p.map(|value| value.floor() as i32);
    let t: [f32; 3] = std::array::from_fn(|i| {
        let f = p[i] - p[i].floor();
        f * f * (3.0 - 2.0 * f)
    });
    let mut total = 0.0;
    for corner in 0..8 {
        let step = [corner & 1, (corner >> 1) & 1, (corner >> 2) & 1];
        let weight: f32 = (0..3)
            .map(|i| if step[i] == 1 { t[i] } else { 1.0 - t[i] })
            .product();
        total += weight * chance(std::array::from_fn(|i| cell[i] + step[i]), seed);
    }
    total
}

/// Noise with smaller noise on it.
fn fbm(at: [f32; 3], scale: f32, seed: i32) -> f32 {
    noise(at, scale, seed) * 0.6 + noise(at, scale * 2.13, seed + 40) * 0.4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skin_stays_near_the_block() {
        for point in [
            [1.075, 0.325, 0.5125],
            [0.0, 0.325, 0.1],
            [-1.075, 0.0, 0.0],
        ] {
            let (position, hollow) = surface(point);
            let moved: f32 = (0..3)
                .map(|i| (position[i] - point[i]).powi(2))
                .sum::<f32>()
                .sqrt();
            assert!(moved < 0.25, "{point:?} moved {moved}");
            assert!(hollow >= 0.0);
        }
    }

    #[test]
    fn a_plain_block_has_six_faces_and_a_floor() {
        let model = brick(false);
        assert_eq!(model.vertices.len(), 6 * 4 + 4);
        assert_eq!(model.indices.len(), 7 * 6);
        assert!(
            model
                .indices
                .iter()
                .all(|&i| (i as usize) < model.vertices.len())
        );
    }
}
