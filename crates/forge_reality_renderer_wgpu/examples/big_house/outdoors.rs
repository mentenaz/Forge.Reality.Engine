// SPDX-License-Identifier: GPL-3.0-or-later
//! The grounds: grass, the pool and its deck, the walkway and drive, the fence
//! and gate posts, the outdoor lights and the garden seats.

use std::f32::consts::FRAC_PI_2;

use crate::house::{DARK_OAK, OAK, STONE, raised, slab};
use crate::plan::{FENCE, LEVEL, LIGHTS, POOL, RISE};
use crate::shapes::{Builder, Frame, V, stuff};

const PAINT: V = [0.7, 0.69, 0.64];
const IRON: V = [0.03, 0.035, 0.04];
const GRASS: V = [0.1, 0.2, 0.04];
const POOL_TILE: V = [0.06, 0.4, 0.58];
const PAVING: V = [0.5, 0.45, 0.36];
/// How deep the pool is.
const DEEP: f32 = -1.3;

/// The ground, cut round the pool.
fn ground(b: &mut Builder) {
    let [left, right, back, front] = POOL;
    let far = 90.0;
    for [x0, x1, z0, z1] in [
        [-far, far, front, far],
        [-far, far, -far, back],
        [-far, left, back, front],
        [right, far, back, front],
    ] {
        let corners = [[x0, 0.0, z1], [x1, 0.0, z1], [x1, 0.0, z0], [x0, 0.0, z0]];
        b.quad(corners, [0.0, 1.0, 0.0], stuff::GROUND, GRASS);
    }
}

/// What lies under the water, kept apart as the water does not mirror it.
pub fn basin(b: &mut Builder) {
    let [left, right, back, front] = POOL;
    // The tiled inside: the floor and four sides.
    slab(b, POOL, [DEEP - 0.1, DEEP], 0.0, stuff::ENAMEL, POOL_TILE);
    for sides in [
        [left - 0.1, left, back, front],
        [right, right + 0.1, back, front],
        [left - 0.1, right + 0.1, back - 0.1, back],
        [left - 0.1, right + 0.1, front, front + 0.1],
    ] {
        slab(
            b,
            sides,
            [DEEP - 0.1, LEVEL + 0.1],
            0.0,
            stuff::ENAMEL,
            POOL_TILE,
        );
    }
    for i in 0..3 {
        let y = -0.14 - 0.3 * i as f32;
        let x = left + 0.35 * (i + 1) as f32;
        slab(
            b,
            [left, x, -11.6, -9.4],
            [y - 0.06, y],
            0.01,
            stuff::ENAMEL,
            POOL_TILE,
        );
    }
}

/// Where the joints between flags fall from one side of a patch to the other:
/// its edges, and every 0.6 m between, counted from the plot's middle.
fn joints(from: f32, to: f32) -> Vec<f32> {
    const WIDE: f32 = 0.6;
    let mut all = vec![from];
    let mut at = (from / WIDE).floor() * WIDE;
    while at < to - 0.08 {
        // No slivers at either edge.
        if at > from + 0.08 {
            all.push(at);
        }
        at += WIDE;
    }
    all.push(to);
    all
}

fn poolside(b: &mut Builder) {
    let [left, right, back, front] = POOL;
    // Coping stones round the edge, and paving round those.
    let paved = |b: &mut Builder, [x0, x1, z0, z1]: [f32; 4], high: f32, color: V| {
        let (wide, deep) = (x1 - x0, z1 - z0);
        let along = (deep / 0.6).ceil() as usize;
        let d = deep / along as f32;
        // The joints along are the same for every patch, so that they run on
        // from one into the next.
        let joints = joints(x0, x0 + wide);
        for (i, pair) in joints.windows(2).enumerate() {
            let (x, w) = (pair[0], pair[1] - pair[0]);
            for j in 0..along {
                let z = z0 + d * j as f32;
                let tint = 0.9 + 0.2 * ((i * 7 + j * 13) % 5) as f32 / 5.0;
                let sides = [x + 0.006, x + w - 0.006, z + 0.006, z + d - 0.006];
                slab(
                    b,
                    sides,
                    [0.0, high],
                    0.01,
                    stuff::STONE,
                    color.map(|c| c * tint),
                );
            }
        }
    };
    let coping = [0.66, 0.62, 0.52];
    paved(
        b,
        [left - 0.35, right + 0.35, front, front + 0.35],
        0.07,
        coping,
    );
    paved(
        b,
        [left - 0.35, right + 0.35, back - 0.35, back],
        0.07,
        coping,
    );
    paved(b, [left - 0.35, left, back, front], 0.07, coping);
    paved(b, [right, right + 0.35, back, front], 0.07, coping);
    let (l, r) = (left - 2.6, right + 2.6);
    let back_door_side = front + 1.6;
    paved(b, [l, r, front + 0.35, back_door_side], 0.035, PAVING);
    paved(b, [l, r, back - 1.35, back - 0.35], 0.035, PAVING);
    paved(
        b,
        [l, left - 0.35, back - 0.35, front + 0.35],
        0.035,
        PAVING,
    );
    paved(
        b,
        [right + 0.35, r, back - 0.35, front + 0.35],
        0.035,
        PAVING,
    );
    // On to the back steps, in the same courses: three flags along from the end.
    paved(b, [r - 1.8, r, back_door_side, -6.0], 0.035, PAVING);
    // One course more down that side, to give the steps room, in the same
    // lengths as what it runs beside.
    for run in [
        [back - 1.35, back - 0.35],
        [back - 0.35, front + 0.35],
        [front + 0.35, back_door_side],
        [back_door_side, -6.0],
    ] {
        paved(b, [r, r + 0.6, run[0], run[1]], 0.035, PAVING);
    }
    // A ladder at one end, and steps in at the other.
    for z in [-9.9, -10.5] {
        let x = right - 0.08;
        b.rod(
            [x, -0.9, z],
            [x, 0.7, z],
            0.025,
            stuff::METAL,
            [0.6, 0.62, 0.65],
        );
        b.rod(
            [x, 0.7, z],
            [right + 0.3, 0.7, z],
            0.025,
            stuff::METAL,
            [0.6, 0.62, 0.65],
        );
        b.rod(
            [right + 0.3, 0.7, z],
            [right + 0.3, 0.07, z],
            0.025,
            stuff::METAL,
            [0.6, 0.62, 0.65],
        );
    }
    // Two loungers and a parasol on the far side.
    for x in [-2.0, 0.6] {
        lounger(b, [x, -13.35]);
    }
    b.rod(
        [-0.7, 0.0, -13.5],
        [-0.7, 2.2, -13.5],
        0.03,
        stuff::METAL,
        PAINT,
    );
    b.turned(
        [-0.7, 1.95, -13.5],
        &[
            [1.5, 0.0],
            [1.45, 0.05],
            [0.03, 0.45],
            [0.0, 0.44],
            [1.4, 0.0],
        ],
        stuff::CLOTH,
        [0.5, 0.08, 0.05],
    );
}

/// A lounger with its head away from the water.
fn lounger(b: &mut Builder, [x, z]: [f32; 2]) {
    slab(
        b,
        [x - 0.33, x + 0.33, z - 0.55, z + 0.75],
        [0.28, 0.33],
        0.015,
        stuff::WOOD,
        OAK,
    );
    slab(
        b,
        [x - 0.3, x + 0.3, z - 0.1, z + 0.72],
        [0.33, 0.4],
        0.03,
        stuff::CLOTH,
        [0.7, 0.68, 0.6],
    );
    for i in 0..5 {
        let up = 0.36 + 0.075 * i as f32;
        let back = z - 0.14 - 0.09 * i as f32;
        slab(
            b,
            [x - 0.3, x + 0.3, back - 0.09, back],
            [up, up + 0.075],
            0.025,
            stuff::CLOTH,
            [0.7, 0.68, 0.6],
        );
    }
    for (dx, dz) in [(-0.28, -0.45), (0.28, -0.45), (-0.28, 0.65), (0.28, 0.65)] {
        b.rod(
            [x + dx, 0.0, z + dz],
            [x + dx, 0.3, z + dz],
            0.025,
            stuff::WOOD,
            DARK_OAK,
        );
    }
}

/// Flags laid along a run from one place to another.
fn walk(b: &mut Builder, from: [f32; 2], to: [f32; 2], wide: f32) {
    let off = [to[0] - from[0], to[1] - from[1]];
    let long = off[0].hypot(off[1]);
    let count = (long / 0.55).ceil().max(1.0) as usize;
    let before = b.frame;
    // The frame's out runs along the walk.
    let angle = (-off[0]).atan2(off[1]);
    b.frame = Some(Frame::WORLD.turned([from[0], 0.0, from[1]], angle));
    let step = long / count as f32;
    for i in 0..count {
        let z = step * (i as f32 + 0.5);
        // Two stones to a course, their joint moving side to side.
        let joint = if i % 2 == 0 { 0.12 } else { -0.15 };
        for (x0, x1) in [(-wide / 2.0, joint), (joint, wide / 2.0)] {
            let tint = 0.85 + 0.3 * ((i * 11 + usize::from(x0 < -0.3) * 3) % 7) as f32 / 7.0;
            b.block(
                [(x0 + x1) / 2.0, 0.018, z],
                [(x1 - x0) / 2.0 - 0.008, 0.018, step / 2.0 - 0.008],
                0.012,
                stuff::STONE,
                PAVING.map(|c| c * tint),
            );
        }
    }
    b.frame = before;
}

fn paths(b: &mut Builder) {
    // The front gate to the porch.
    walk(b, [-1.5, 11.9], [-1.5, 6.55], 1.2);
    // Along the porch from the drive to the front walk.
    walk(b, [7.3, 7.0], [-0.9, 7.0], 1.0);
    // From the porch step, round the left of the house, to the pool.
    walk(b, [-2.1, 7.0], [-11.9, 7.0], 1.0);
    walk(b, [-12.4, 7.5], [-12.4, -7.4], 1.0);
    walk(b, [-12.9, -7.8], [-6.6, -7.8], 1.0);
    // The drive to the garage, in setts.
    let mut z = 4.1;
    let mut row = 0;
    while z < 11.95 {
        let mut x: f32 = 7.3 - if row % 2 == 1 { 0.2 } else { 0.0 };
        while x < 10.7 {
            let tint = 0.8 + 0.4 * ((row * 5 + (x * 10.0) as usize) % 7) as f32 / 7.0;
            let sides = [
                x.max(7.3) + 0.006,
                (x + 0.4).min(10.7) - 0.006,
                z,
                z + 0.238,
            ];
            slab(
                b,
                sides,
                [0.0, 0.03],
                0.01,
                stuff::STONE,
                [0.22, 0.2, 0.19].map(|c| c * tint),
            );
            x += 0.4;
        }
        z += 0.25;
        row += 1;
    }
}

/// A picket fence from one place to another, with its posts.
fn fence(b: &mut Builder, from: [f32; 2], to: [f32; 2]) {
    let off = [to[0] - from[0], to[1] - from[1]];
    let long = off[0].hypot(off[1]);
    let before = b.frame;
    // The frame's across runs along the fence.
    let angle = off[1].atan2(off[0]);
    b.frame = Some(Frame::WORLD.turned([from[0], 0.0, from[1]], angle));
    let bays = (long / 1.8).ceil().max(1.0) as usize;
    let bay = long / bays as f32;
    for i in 0..=bays {
        let x = bay * i as f32;
        b.block(
            [x, 0.65, 0.0],
            [0.06, 0.65, 0.06],
            0.012,
            stuff::SHINY,
            PAINT,
        );
        b.block(
            [x, 1.32, 0.0],
            [0.075, 0.025, 0.075],
            0.012,
            stuff::SHINY,
            PAINT,
        );
    }
    for y in [0.35, 0.95] {
        b.block(
            [long / 2.0, y, 0.0],
            [long / 2.0, 0.035, 0.018],
            0.006,
            stuff::SHINY,
            PAINT,
        );
    }
    let pickets = (long / 0.15).floor() as usize;
    for i in 1..pickets {
        let x = long * i as f32 / pickets as f32;
        b.block(
            [x, 0.6, 0.03],
            [0.035, 0.54, 0.01],
            0.006,
            stuff::SHINY,
            PAINT,
        );
        b.ball([x, 1.14, 0.03], 0.035, stuff::SHINY, PAINT);
    }
    b.frame = before;
}

fn boundary(b: &mut Builder) {
    let [left, right, back, front] = FENCE;
    fence(b, [left, back], [right, back]);
    fence(b, [left, back], [left, front]);
    fence(b, [right, back], [right, front]);
    fence(b, [left, front], [-2.25, front]);
    fence(b, [-0.75, front], [7.05, front]);
    fence(b, [10.95, front], [right, front]);
    // Stone pillars either side of each gate.
    for x in [-2.25, -0.75, 7.0, 11.0] {
        slab(
            b,
            [x - 0.16, x + 0.16, front - 0.16, front + 0.16],
            [0.0, 1.35],
            0.02,
            stuff::STONE,
            STONE,
        );
        slab(
            b,
            [x - 0.2, x + 0.2, front - 0.2, front + 0.2],
            [1.35, 1.43],
            0.02,
            stuff::STONE,
            [0.6, 0.56, 0.48],
        );
    }
}

/// The lamps out of doors, each where the shader throws its light from.
fn lights(b: &mut Builder) {
    for [x, y, z] in LIGHTS {
        if y < 1.2 {
            // A bollard: a post with a globe under a cap.
            b.rod([x, 0.0, z], [x, y - 0.08, z], 0.035, stuff::METAL, IRON);
            b.block([x, 0.02, z], [0.08, 0.02, 0.08], 0.01, stuff::PLAIN, IRON);
            b.ball([x, y, z], 0.075, stuff::BULB, [1.0, 0.85, 0.6]);
            b.turned(
                [x, y + 0.065, z],
                &[[0.115, 0.0], [0.1, 0.02], [0.02, 0.06], [0.0, 0.065]],
                stuff::PLAIN,
                IRON,
            );
        } else {
            // A lantern, on a wall or a pillar.
            b.ball([x, y, z], 0.07, stuff::BULB, [1.0, 0.85, 0.6]);
            for (dy, half) in [(-0.1, 0.075), (0.11, 0.105)] {
                b.block(
                    [x, y + dy, z],
                    [half, 0.018, half],
                    0.012,
                    stuff::PLAIN,
                    IRON,
                );
            }
            for dx in [-0.065, 0.065] {
                for dz in [-0.065, 0.065] {
                    b.rod(
                        [x + dx, y - 0.1, z + dz],
                        [x + dx, y + 0.11, z + dz],
                        0.008,
                        stuff::METAL,
                        IRON,
                    );
                }
            }
        }
    }
}

fn seat(b: &mut Builder, at: [f32; 2], angle: f32) {
    let before = b.frame;
    b.frame = Some(Frame::WORLD.turned([at[0], 0.0, at[1]], angle));
    for i in 0..4 {
        let z = 0.09 * i as f32;
        b.block(
            [0.0, 0.44, z - 0.1],
            [0.75, 0.018, 0.038],
            0.01,
            stuff::WOOD,
            OAK,
        );
        let y = 0.6 + 0.09 * i as f32;
        b.block(
            [0.0, y, -0.2 - 0.012 * i as f32],
            [0.75, 0.038, 0.016],
            0.01,
            stuff::WOOD,
            OAK,
        );
    }
    for x in [-0.72, 0.72] {
        b.rod([x, 0.0, 0.17], [x, 0.64, 0.17], 0.025, stuff::METAL, IRON);
        b.rod([x, 0.0, -0.16], [x, 0.96, -0.24], 0.025, stuff::METAL, IRON);
        b.rod([x, 0.63, -0.2], [x, 0.63, 0.19], 0.025, stuff::WOOD, OAK);
    }
    b.frame = before;
}

pub fn build(b: &mut Builder) {
    ground(b);
    poolside(b);
    paths(b);
    boundary(b);
    lights(b);
    // The porch's bench, up on its floor.
    raised(b, RISE + 0.07, |b| seat(b, [1.0, 4.4], 0.0));
    seat(b, [-13.8, 1.0], -FRAC_PI_2);
}

/// What stands about the grounds, as things in a walker's way.
pub fn solids() -> Vec<[f32; 4]> {
    let mut all = vec![
        [1.0, 4.4, 0.8, 0.3],
        [-13.8, 1.0, 0.3, 0.8],
        [-2.0, -13.25, 0.4, 0.75],
        [0.6, -13.25, 0.4, 0.75],
        [-0.7, -13.5, 0.06, 0.06],
    ];
    all.extend(
        LIGHTS
            .iter()
            .filter(|l| l[1] < 1.2)
            .map(|&[x, _, z]| [x, z, 0.08, 0.08]),
    );
    all
}

#[cfg(test)]
mod tests {
    use super::joints;

    #[test]
    fn flags_beside_one_another_share_their_joints() {
        let (long, short) = (joints(-6.6, 6.6), joints(4.35, 6.6));
        for at in &short[1..short.len() - 1] {
            assert!(long.iter().any(|other| (other - at).abs() < 1.0e-4), "{at}");
        }
    }
}
