// SPDX-License-Identifier: GPL-3.0-or-later
//! Builds the triangles of simple shapes, each corner carrying the way its
//! face looks, a colour, what it is made of and which moving part it is on.

/// What a surface is made of; the drawing program numbers them the same way.
pub mod stuff {
    pub const PLAIN: u32 = 0;
    pub const WOOD: u32 = 1;
    pub const CLOTH: u32 = 2;
    pub const SHINY: u32 = 3;
    pub const WALL: u32 = 4;
    pub const STONE: u32 = 5;
    pub const PAINT: u32 = 6;
    pub const GLASS: u32 = 7;
    pub const LEADED: u32 = 8;
    pub const GROUND: u32 = 9;
    pub const BOARDS: u32 = 10;
    pub const RUG: u32 = 11;
    pub const BRICK: u32 = 12;
    pub const BULB: u32 = 13;
    pub const METAL: u32 = 14;
    pub const ENAMEL: u32 = 15;
    /// Brushed stainless steel, its grain running level.
    #[allow(dead_code)] // Only the fittings study has steel.
    pub const STEEL: u32 = 16;
    #[allow(dead_code)] // Only the cup study has copper this bright.
    pub const COPPER: u32 = 17;
    /// The face of a drink: wet, and mirroring the room more the flatter it
    /// is seen.
    #[allow(dead_code)] // Only the cottage's mugs hold drinks.
    pub const LIQUID: u32 = 18;
    /// Colours taken from a photo, which has its own light, and so given none.
    #[allow(dead_code)] // Only the cottage's mugs hold drinks.
    pub const PICTURE: u32 = 19;
    /// A drinking glass: clear, with the room glancing off it.
    #[allow(dead_code)] // Not every study lays a table.
    pub const CRYSTAL: u32 = 20;
    /// Soap foam: white, soft and finely speckled, with hardly a shadow.
    #[allow(dead_code)] // Not every study runs a bath.
    pub const FOAM: u32 = 21;
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    /// What it is made of in the low byte, and the moving part above that.
    pub look: u32,
}

pub type V = [f32; 3];

pub fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V, by: f32) -> V {
    a.map(|x| x * by)
}

pub fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn unit(v: V) -> V {
    scale(v, 1.0 / dot(v, v).sqrt().max(1.0e-9))
}

/// Where something is built: its origin, and the ways its x and z run. Its y is
/// always up.
#[derive(Clone, Copy)]
pub struct Frame {
    pub origin: V,
    pub across: V,
    pub out: V,
}

impl Frame {
    pub const WORLD: Self = Self {
        origin: [0.0; 3],
        across: [1.0, 0.0, 0.0],
        out: [0.0, 0.0, 1.0],
    };

    /// A way, from the frame's to the world's.
    pub fn way(&self, v: V) -> V {
        add(
            add(scale(self.across, v[0]), [0.0, v[1], 0.0]),
            scale(self.out, v[2]),
        )
    }

    /// A place, from the frame's to the world's.
    pub fn place(&self, v: V) -> V {
        add(self.origin, self.way(v))
    }

    /// A frame standing at a place in this one, turned about the upright.
    pub fn turned(&self, at: V, angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self {
            origin: self.place(at),
            across: self.way([cos, 0.0, sin]),
            out: self.way([-sin, 0.0, cos]),
        }
    }
}

/// The triangles being gathered: solid ones, and panes that are seen through.
#[derive(Default)]
pub struct Builder {
    pub solid: Vec<Vertex>,
    pub glass: Vec<Vertex>,
    pub frame: Option<Frame>,
    pub part: u32,
}

impl Builder {
    fn frame(&self) -> Frame {
        self.frame.unwrap_or(Frame::WORLD)
    }

    /// One triangle, its corners given in the frame with the way each faces.
    /// They are put in order so that the front is the side they face.
    pub fn triangle(&mut self, corners: [(V, V); 3], stuff: u32, color: V) {
        let [a, b, c] = corners;
        let face = cross(sub(b.0, a.0), sub(c.0, a.0));
        let toward = add(add(a.1, b.1), c.1);
        let back = dot(face, toward) < 0.0;
        self.wound(if back { [a, c, b] } else { corners }, stuff, color);
    }

    /// One triangle whose corners are already in order, counterclockwise seen
    /// from its front: for a shape whose smooth shading leans too far from its
    /// faces to tell the front by.
    pub fn wound(&mut self, corners: [(V, V); 3], stuff: u32, color: V) {
        let frame = self.frame();
        let placed = corners.map(|(p, n)| (frame.place(p), unit(frame.way(n))));
        let face = cross(sub(placed[1].0, placed[0].0), sub(placed[2].0, placed[0].0));
        if dot(face, face) < 1.0e-14 {
            return;
        }
        let look = stuff | (self.part << 8);
        let list = if [stuff::GLASS, stuff::LEADED, stuff::CRYSTAL].contains(&stuff) {
            &mut self.glass
        } else {
            &mut self.solid
        };
        list.extend(placed.map(|(position, normal)| Vertex {
            position,
            normal,
            color,
            look,
        }));
    }

    /// A triangle of one face, each corner with a colour of its own.
    #[allow(dead_code)] // Only the cottage's drinks are shaded so.
    pub fn shaded(&mut self, corners: [(V, V); 3], normal: V, stuff: u32) {
        let before = self.solid.len();
        self.triangle(corners.map(|(p, _)| (p, normal)), stuff, corners[0].1);
        let frame = self.frame();
        // The corners may have been put in another order.
        for vertex in &mut self.solid[before..] {
            for (p, color) in corners {
                let gap = sub(vertex.position, frame.place(p));
                if dot(gap, gap) < 1.0e-12 {
                    vertex.color = color;
                }
            }
        }
    }

    /// A flat four-cornered face, corners given in turn round it.
    pub fn quad(&mut self, corners: [V; 4], normal: V, stuff: u32, color: V) {
        let [a, b, c, d] = corners.map(|p| (p, normal));
        self.triangle([a, b, c], stuff, color);
        self.triangle([a, c, d], stuff, color);
    }

    /// A box with its edges eased by `round`; with none it is sharp.
    pub fn block(&mut self, middle: V, half: V, round: f32, stuff: u32, color: V) {
        let round = round.min(half[0]).min(half[1]).min(half[2]);
        // Steps across the eased part of each edge.
        let steps: usize = if round > 0.03 {
            4
        } else if round > 0.0005 {
            2
        } else {
            0
        };
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for side in [-1.0_f32, 1.0] {
                // Where the face is divided, from one edge to the other.
                let marks = |a: usize| -> Vec<f32> {
                    let flat = half[a] - round;
                    if steps == 0 {
                        return vec![-half[a], half[a]];
                    }
                    let low = (0..=steps).map(|i| -half[a] + round * i as f32 / steps as f32);
                    let high = (0..=steps).map(|i| flat + round * i as f32 / steps as f32);
                    low.chain(high).collect()
                };
                let (us, vs) = (marks(u), marks(v));
                let corner = |x: f32, y: f32| -> (V, V) {
                    let mut p = [0.0; 3];
                    p[axis] = side * half[axis];
                    p[u] = x;
                    p[v] = y;
                    let mut normal = [0.0; 3];
                    normal[axis] = side;
                    if steps > 0 {
                        // Pull the point onto the rounded surface.
                        let core: V = std::array::from_fn(|i| {
                            p[i].clamp(-(half[i] - round), half[i] - round)
                        });
                        normal = unit(sub(p, core));
                        p = add(core, scale(normal, round));
                    }
                    (add(middle, p), normal)
                };
                for i in 0..us.len() - 1 {
                    for j in 0..vs.len() - 1 {
                        let a = corner(us[i], vs[j]);
                        let b = corner(us[i + 1], vs[j]);
                        let c = corner(us[i + 1], vs[j + 1]);
                        let d = corner(us[i], vs[j + 1]);
                        self.triangle([a, b, c], stuff, color);
                        self.triangle([a, c, d], stuff, color);
                    }
                }
            }
        }
    }

    /// A round bar from one place to another, closed at its ends.
    pub fn rod(&mut self, from: V, to: V, radius: f32, stuff: u32, color: V) {
        let along = unit(sub(to, from));
        let other = if along[1].abs() > 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let a = unit(cross(along, other));
        let b = cross(along, a);
        const SIDES: usize = 10;
        let around = |i: usize| {
            let (sin, cos) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
            add(scale(a, cos), scale(b, sin))
        };
        for i in 0..SIDES {
            let (n, m) = (around(i), around(i + 1));
            let [p, q] = [from, to].map(|end| add(end, scale(n, radius)));
            let [r, s] = [from, to].map(|end| add(end, scale(m, radius)));
            self.triangle([(p, n), (r, m), (s, m)], stuff, color);
            self.triangle([(p, n), (s, m), (q, n)], stuff, color);
            let back = scale(along, -1.0);
            self.triangle([(from, back), (p, back), (r, back)], stuff, color);
            self.triangle([(to, along), (q, along), (s, along)], stuff, color);
        }
    }

    /// A shape turned about an upright line through `middle`, from its outline
    /// as pairs of radius and height, bottom to top.
    pub fn turned(&mut self, middle: V, outline: &[[f32; 2]], stuff: u32, color: V) {
        const SIDES: usize = 20;
        let around = |i: usize, [radius, height]: [f32; 2]| -> V {
            let (sin, cos) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
            add(middle, [radius * cos, height, radius * sin])
        };
        for pair in outline.windows(2) {
            let (low, high) = (pair[0], pair[1]);
            let (out, up) = (high[1] - low[1], low[0] - high[0]);
            for i in 0..SIDES {
                let facing = |j: usize| {
                    let (sin, cos) = (j as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
                    [out * cos, up, out * sin]
                };
                let (n, m) = (facing(i), facing(i + 1));
                let a = (around(i, low), n);
                let b = (around(i + 1, low), m);
                let c = (around(i + 1, high), m);
                let d = (around(i, high), n);
                self.triangle([a, b, c], stuff, color);
                self.triangle([a, c, d], stuff, color);
            }
        }
    }

    /// A ball.
    pub fn ball(&mut self, middle: V, radius: f32, stuff: u32, color: V) {
        self.block(middle, [radius; 3], radius, stuff, color);
    }

    /// A ring facing out of the frame, between two radii and two depths.
    pub fn ring(&mut self, middle: V, radii: [f32; 2], depth: f32, stuff: u32, color: V) {
        const SIDES: usize = 48;
        let [inner, outer] = radii;
        for i in 0..SIDES {
            let turn = |j: usize| (j as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
            let at = |j: usize, radius: f32, z: f32| {
                let (sin, cos) = turn(j);
                add(middle, [radius * cos, radius * sin, z])
            };
            for (z, way) in [(depth, 1.0), (-depth, -1.0)] {
                let face = [
                    at(i, inner, z),
                    at(i, outer, z),
                    at(i + 1, outer, z),
                    at(i + 1, inner, z),
                ];
                self.quad(face, [0.0, 0.0, way], stuff, color);
            }
            for (radius, way) in [(outer, 1.0), (inner, -1.0)] {
                if radius <= 0.0 {
                    continue;
                }
                let facing = |j: usize| {
                    let (sin, cos) = turn(j);
                    [way * cos, way * sin, 0.0]
                };
                let a = (at(i, radius, -depth), facing(i));
                let b = (at(i + 1, radius, -depth), facing(i + 1));
                let c = (at(i + 1, radius, depth), facing(i + 1));
                let d = (at(i, radius, depth), facing(i));
                self.triangle([a, b, c], stuff, color);
                self.triangle([a, c, d], stuff, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Builder, cross, dot, stuff, sub};

    // The front of a triangle is the side it looks from counterclockwise.
    #[test]
    fn shapes_face_outward() {
        let mut builder = Builder::default();
        builder.block([0.0; 3], [1.0, 0.5, 0.25], 0.1, stuff::PLAIN, [1.0; 3]);
        builder.rod([0.0; 3], [0.0, 1.0, 0.3], 0.1, stuff::PLAIN, [1.0; 3]);
        for corners in builder.solid.chunks(3) {
            let face = cross(
                sub(corners[1].position, corners[0].position),
                sub(corners[2].position, corners[0].position),
            );
            assert!(dot(face, corners[0].normal) > 0.0);
        }
    }
}
