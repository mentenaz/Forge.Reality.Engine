// SPDX-License-Identifier: GPL-3.0-or-later
//! A rough trial of walk mode (`docs/WALK_MODE_PROTOTYPE.md`): a database
//! schema as a town to walk about in. Tables are buildings with a floor of
//! windows for each column, standing on its own block of a street grid, and
//! relations are lines along the streets. Blocks without a table are parks.
//! The sky, the fading distance and the trees are from the leaf study
//! (`scenery.rs`).
//!
//! ```text
//! cargo run --release -p forge-reality-engine-demo --example walk [-- <schema.json>]
//! ```
//!
//! `W A S D` walk, `Shift` runs, dragging with the mouse or the arrow keys
//! look about, `Tab` shows the town from above, `G` stills or starts the wind
//! and `R` goes back to the start.

mod scenery;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use forge_reality_engine::{
    Camera, Footprint, Mesh, MeshFace, Projection, Schema, SchemaScene, Transform, Walker, limits,
    parse_schema,
};
use forge_reality_renderer_wgpu::{FrameTarget, GpuMeshRenderer};
use forge_reality_viewer::{Frames, read_text};
use gpui::{
    App, AppContext as _, Bounds, Context, FocusHandle, ImageSource, IntoElement, KeyDownEvent,
    KeyUpEvent, ModifiersChangedEvent, MouseButton, MouseMoveEvent, Pixels, Point, Render,
    RenderImage, Window, WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, rgba, size,
};
use image::{Frame, RgbaImage};
use scenery::{Scenery, Tree};

/// Opened when no file is named, from the repository root.
const DEFAULT_FILE: &str = "examples/schemas/memory.json";
/// Half the width of a building, in metres or so.
const HALF_BUILDING: f32 = 3.0;
/// A floor's height, and the plain band under the first and over the last.
const FLOOR_HEIGHT: f32 = 1.5;
const PLINTH: f32 = 0.6;
/// Floors past this are not built: a few very wide tables would be towers.
const MAX_FLOORS: usize = 60;
/// The window openings of one floor, as their left and right edges along a
/// wall running from -1 to 1.
const WINDOWS: [[f32; 2]; 3] = [[-0.78, -0.38], [-0.2, 0.2], [0.38, 0.78]];
/// How far a window is set back, as a share of half the building's width.
const RECESS: f32 = 0.12;
const GLASS_COLOR: u32 = 0xf2d68c;
/// One city block and the street beside it, and half the paved block.
const BLOCK: f32 = 16.0;
const HALF_LOT: f32 = 5.5;
/// Half the width of a relation's line, and how far apart lines run side by
/// side in a street.
const HALF_ROAD: f32 = 0.22;
const LANE: f32 = 0.7;
/// Metres a second.
const WALK_SPEED: f32 = 7.0;
const RUN_SPEED: f32 = 24.0;
/// Radians a second with the arrow keys, and radians a pixel of dragging.
const TURN_SPEED: f32 = 1.8;
const DRAG_TURN: f32 = 0.004;
/// Signs are shown this far off, and at most this many.
const SIGN_RANGE: f32 = 90.0;
const MAX_SIGNS: usize = 25;
const MAP_SIZE: f32 = 240.0;
/// Walls by how many columns the table has: few, some, many.
const COLORS: [u32; 3] = [0x3d8bd4, 0x2fae8f, 0xd9962b];
const ROAD_COLOR: u32 = 0xffc94d;
const STREET_COLOR: u32 = 0x3a404c;
const LOT_COLOR: u32 = 0x8d96a6;
const GRASS_COLOR: u32 = 0x3f7d4c;
const PATH_COLOR: u32 = 0xb9aa8c;
const WATER_COLOR: u32 = 0x3b9fd6;
/// Half the width of a tree's trunk.
const HALF_TRUNK: f32 = 0.3;

struct Building {
    name: String,
    columns: usize,
    middle: [f32; 2],
    top: f32,
}

struct Town {
    buildings: Vec<Building>,
    footprints: Vec<Footprint>,
    meshes: Vec<(Mesh, Transform)>,
    /// Every tree, in the parks and round about.
    trees: Vec<Tree>,
    /// The middles of the blocks without a table.
    parks: Vec<[f32; 2]>,
    /// The straight stretches of the roads, for the map.
    roads: Vec<[[f32; 2]; 2]>,
    /// The corners of the ground it covers.
    min: [f32; 2],
    max: [f32; 2],
}

impl Town {
    /// The viewer's layout of the schema, spread out and then moved onto city
    /// blocks.
    fn of(schema: Schema) -> anyhow::Result<Self> {
        let scene = SchemaScene::new(schema);
        anyhow::ensure!(!scene.nodes().is_empty(), "The schema has no tables");
        let spread = HALF_BUILDING / scene.nodes()[0].transform.scale[0];
        let mut town = Self {
            buildings: Vec::new(),
            footprints: Vec::new(),
            meshes: Vec::new(),
            trees: Vec::new(),
            parks: Vec::new(),
            roads: Vec::new(),
            min: [f32::MAX; 2],
            max: [f32::MIN; 2],
        };
        let rough: Vec<[f32; 2]> = scene
            .nodes()
            .iter()
            .map(|node| {
                let [x, _, z] = node.transform.translation;
                [x * spread, z * spread]
            })
            .collect();
        let blocks = city_blocks(&rough);
        for (node, &block) in scene.nodes().iter().zip(&blocks) {
            let table = &scene.schema().tables[node.table_index];
            let middle = block.map(|index| index as f32 * BLOCK);
            let columns = table.columns.len();
            let floors = columns.clamp(1, MAX_FLOORS);
            let half_height = PLINTH + FLOOR_HEIGHT * floors as f32 / 2.0;
            let color = COLORS[match columns {
                0..=5 => 0,
                6..=10 => 1,
                _ => 2,
            }];
            town.meshes.push((
                building(floors, color)?,
                Transform::new(
                    [middle[0], half_height, middle[1]],
                    [0.0; 3],
                    [HALF_BUILDING, half_height, HALF_BUILDING],
                ),
            ));
            town.meshes.push(slab(
                middle.map(|value| value - HALF_LOT),
                middle.map(|value| value + HALF_LOT),
                [0.04, 0.12],
                LOT_COLOR,
            ));
            town.footprints.push(Footprint {
                min: middle.map(|value| value - HALF_BUILDING),
                max: middle.map(|value| value + HALF_BUILDING),
            });
            for (axis, value) in middle.into_iter().enumerate() {
                town.min[axis] = town.min[axis].min(value - BLOCK / 2.0);
                town.max[axis] = town.max[axis].max(value + BLOCK / 2.0);
            }
            town.buildings.push(Building {
                name: table.name.clone(),
                columns,
                middle,
                top: 2.0 * half_height,
            });
        }
        // Every block of the grid that no table stands on.
        let columns = blocks.iter().map(|block| block[0]).max().unwrap_or(0);
        let rows = blocks.iter().map(|block| block[1]).max().unwrap_or(0);
        let built: HashSet<[i32; 2]> = blocks.iter().copied().collect();
        for x in 0..=columns {
            for z in 0..=rows {
                if !built.contains(&[x, z]) {
                    town.park([x, z])?;
                }
            }
        }
        // The ground of the streets, under every block.
        town.meshes.push(slab(
            town.min.map(|value| value - 2.0),
            town.max.map(|value| value + 2.0),
            [0.0, 0.04],
            STREET_COLOR,
        ));
        town.woods();
        let place = |name: &str| town.buildings.iter().position(|b| b.name == name);
        let mut joined = HashSet::new();
        let pairs: Vec<([f32; 2], [f32; 2])> = scene
            .schema()
            .relations
            .iter()
            .filter_map(|relation| {
                let (from, to) = (place(&relation.from_table)?, place(&relation.to_table)?);
                (from != to && joined.insert((from.min(to), from.max(to))))
                    .then(|| (town.buildings[from].middle, town.buildings[to].middle))
            })
            .collect();
        for (number, (from, to)) in pairs.into_iter().enumerate() {
            for leg in route(from, to, (number % 5) as f32 * LANE - 2.0 * LANE).windows(2) {
                let (a, b) = (leg[0], leg[1]);
                if a == b {
                    continue;
                }
                town.roads.push([a, b]);
                town.meshes.push(slab(
                    [a[0].min(b[0]) - HALF_ROAD, a[1].min(b[1]) - HALF_ROAD],
                    [a[0].max(b[0]) + HALF_ROAD, a[1].max(b[1]) + HALF_ROAD],
                    [0.04, 0.16],
                    ROAD_COLOR,
                ));
            }
        }
        Ok(town)
    }

    /// Fills an empty block: grass and trees, and in some a pond. What goes
    /// where depends only on the block, so the town is the same every time.
    fn park(&mut self, [column, row]: [i32; 2]) -> anyhow::Result<()> {
        let middle = [column as f32 * BLOCK, row as f32 * BLOCK];
        let at = |[x, z]: [f32; 2]| [middle[0] + x, middle[1] + z];
        let seed = (column * 7 + row * 13).unsigned_abs() as usize;
        self.parks.push(middle);
        self.meshes.push(slab(
            at([-HALF_LOT, -HALF_LOT]),
            at([HALF_LOT, HALF_LOT]),
            [0.04, 0.12],
            GRASS_COLOR,
        ));
        let pond = seed % 5 == 2;
        if pond {
            self.meshes.push(slab(
                at([-3.2, -2.4]),
                at([3.2, 2.4]),
                [0.12, 0.18],
                WATER_COLOR,
            ));
            self.footprints.push(Footprint {
                min: at([-3.2, -2.4]),
                max: at([3.2, 2.4]),
            });
        } else {
            self.meshes.push(slab(
                at([-0.7, -HALF_LOT]),
                at([0.7, HALF_LOT]),
                [0.12, 0.14],
                PATH_COLOR,
            ));
        }
        // Near the corners, so that the path and the pond stay clear.
        let places = [[-3.8, -3.8], [3.6, -3.5], [-3.4, 3.7], [3.9, 3.8]];
        for (number, place) in places.into_iter().enumerate() {
            // Some corners are left bare.
            if (seed + number) % 4 == 3 {
                continue;
            }
            let [x, z] = at(place);
            let size = 0.9 + ((seed + number * 2) % 4) as f32 * 0.2;
            self.trees
                .push(Tree::new([x, z], size, (seed * 5 + number) as u32));
            self.footprints.push(Footprint {
                min: [x - HALF_TRUNK, z - HALF_TRUNK],
                max: [x + HALF_TRUNK, z + HALF_TRUNK],
            });
        }
        Ok(())
    }

    /// Trees round the outside of the town, to fade into the distance.
    fn woods(&mut self) {
        const DEEP: f32 = 110.0;
        const APART: f32 = 11.0;
        let min = self.min.map(|value| value - DEEP);
        let max = self.max.map(|value| value + DEEP);
        let across = [0, 1].map(|axis| ((max[axis] - min[axis]) / APART) as u32);
        let start = self.start().position;
        for row in 0..across[1] {
            for column in 0..across[0] {
                let seed = row * 977 + column;
                let at = [
                    min[0] + (column as f32 + noise(seed * 3 + 1)) * APART,
                    min[1] + (row as f32 + noise(seed * 3 + 2)) * APART,
                ];
                // Clear of the town and of where a walk begins, and only here
                // and there.
                let inside = (0..2)
                    .all(|axis| at[axis] > self.min[axis] - 6.0 && at[axis] < self.max[axis] + 6.0);
                let near_start = (at[0] - start[0]).hypot(at[1] - start[1]) < 24.0;
                if inside || near_start || noise(seed * 3 + 3) > 0.45 {
                    continue;
                }
                let size = 0.9 + noise(seed * 5 + 4) * 0.9;
                self.trees.push(Tree::new(at, size, seed));
                self.footprints.push(Footprint {
                    min: at.map(|value| value - HALF_TRUNK),
                    max: at.map(|value| value + HALF_TRUNK),
                });
            }
        }
    }

    /// Whether a building other than `own` stands between two points.
    fn hides(&self, from: [f32; 3], to: [f32; 3], own: &Building) -> bool {
        self.buildings.iter().any(|building| {
            if std::ptr::eq(building, own) {
                return false;
            }
            let [x, z] = building.middle;
            let low = [x - HALF_BUILDING, 0.0, z - HALF_BUILDING];
            let high = [x + HALF_BUILDING, building.top, z + HALF_BUILDING];
            // The share of the way along which the line is inside the box.
            let mut inside = [0.0_f32, 1.0];
            for axis in 0..3 {
                let along = to[axis] - from[axis];
                if along.abs() < 1.0e-6 {
                    if from[axis] < low[axis] || from[axis] > high[axis] {
                        return false;
                    }
                    continue;
                }
                let a = (low[axis] - from[axis]) / along;
                let b = (high[axis] - from[axis]) / along;
                inside = [inside[0].max(a.min(b)), inside[1].min(a.max(b))];
            }
            inside[0] < inside[1]
        })
    }

    /// Outside the town on one side, facing it.
    fn start(&self) -> Walker {
        Walker::new([(self.min[0] + self.max[0]) / 2.0, self.max[1] + 18.0])
    }

    /// How far a camera must see to take in the whole town from anywhere near.
    fn reach(&self) -> f32 {
        3.0 * (self.max[0] - self.min[0]).hypot(self.max[1] - self.min[1]) + 100.0
    }

    /// The whole town from straight above.
    fn overhead(&self, width: f32, height: f32) -> Camera {
        let mut camera = Camera {
            projection: Projection::for_scene(self.reach()),
            ..Camera::top()
        };
        let corners: Vec<[f32; 3]> = [self.min, self.max]
            .iter()
            .flat_map(|a| [[a[0], 0.0, self.min[1]], [a[0], 0.0, self.max[1]]])
            .collect();
        camera.fit_to_points(&corners, width, height, 0.1);
        camera
    }
}

/// A number from 0 to 1 that looks random and is always the same for `n`.
fn noise(n: u32) -> f32 {
    (n.wrapping_mul(2_654_435_761) >> 16) as f32 / 65_535.0
}

/// A flat box covering the ground from `min` to `max`, between two heights.
fn slab(min: [f32; 2], max: [f32; 2], [low, high]: [f32; 2], color: u32) -> (Mesh, Transform) {
    (
        Mesh::cube().recolored(color),
        Transform::new(
            [
                (min[0] + max[0]) / 2.0,
                (low + high) / 2.0,
                (min[1] + max[1]) / 2.0,
            ],
            [0.0; 3],
            [
                (max[0] - min[0]) / 2.0,
                (high - low) / 2.0,
                (max[1] - min[1]) / 2.0,
            ],
        ),
    )
}

/// The city block, as column and row, for each of some places: the nearest
/// free one, with empty columns and rows of blocks then closed up so that the
/// town has no wide gaps.
fn city_blocks(places: &[[f32; 2]]) -> Vec<[i32; 2]> {
    let mut taken = HashSet::new();
    let mut blocks = Vec::with_capacity(places.len());
    for place in places {
        let wanted = place.map(|value| (value / BLOCK).round() as i32);
        // Rings of blocks around the wanted one, until one is free.
        let free = (0..).find_map(|ring: i32| {
            (-ring..=ring)
                .flat_map(|x| (-ring..=ring).map(move |z| [x, z]))
                .map(|[x, z]| [wanted[0] + x, wanted[1] + z])
                .filter(|block| !taken.contains(block))
                .min_by_key(|block| (block[0] - wanted[0]).pow(2) + (block[1] - wanted[1]).pow(2))
        });
        let block = free.unwrap_or(wanted);
        taken.insert(block);
        blocks.push(block);
    }
    for axis in 0..2 {
        let mut used: Vec<i32> = blocks.iter().map(|block| block[axis]).collect();
        used.sort_unstable();
        used.dedup();
        for block in &mut blocks {
            block[axis] = used.binary_search(&block[axis]).unwrap_or(0) as i32;
        }
    }
    blocks
}

/// The way from one building to another along the streets: out of the front,
/// along to the street beside the other, up or down it, and along to its
/// front. `lane` shifts it within the streets so that routes can be told apart.
fn route(from: [f32; 2], to: [f32; 2], lane: f32) -> [[f32; 2]; 6] {
    let street = |middle: f32| middle + BLOCK / 2.0 + lane;
    let (leave, arrive) = (street(from[1]), street(to[1]));
    // The street on the side of the other building that faces this one.
    let side = if from[0] < to[0] { -1.0 } else { 1.0 };
    let turn = to[0] + side * BLOCK / 2.0 + lane;
    let door = [from[0] + lane, to[0] + lane];
    [
        [door[0], from[1] + HALF_BUILDING],
        [door[0], leave],
        [turn, leave],
        [turn, arrive],
        [door[1], arrive],
        [door[1], to[1] + HALF_BUILDING],
    ]
}

/// A building from -1 to 1 each way, to be scaled to its size: a floor of
/// cross-paned windows cut into all four walls for each of `floors`.
fn building(floors: usize, color: u32) -> anyhow::Result<Mesh> {
    let height = 2.0 * PLINTH + FLOOR_HEIGHT * floors as f32;
    // A height above the ground on the mesh's scale.
    let level = |above: f32| above / height * 2.0 - 1.0;
    // Where the walls change across and up: the edges of the windows.
    let mut across = vec![-1.0];
    across.extend(WINDOWS.iter().flatten().copied());
    across.push(1.0);
    let mut up = vec![-1.0];
    for floor in 0..floors {
        let base = PLINTH + FLOOR_HEIGHT * floor as f32;
        up.push(level(base + FLOOR_HEIGHT * 0.22));
        up.push(level(base + FLOOR_HEIGHT * 0.78));
    }
    up.push(1.0);

    let mut vertices: Vec<[f32; 3]> = Vec::new();
    let mut faces = Vec::new();
    let mut quad = |corners: [[f32; 3]; 4], color: u32| {
        let first = vertices.len();
        vertices.extend(corners);
        faces.push(MeshFace::new(
            vec![first, first + 1, first + 2, first + 3],
            color,
        ));
    };
    // Each wall by its outward direction and the one to its right seen from
    // outside.
    let walls: [([f32; 2], [f32; 2]); 4] = [
        ([0.0, 1.0], [1.0, 0.0]),
        ([1.0, 0.0], [0.0, -1.0]),
        ([0.0, -1.0], [-1.0, 0.0]),
        ([-1.0, 0.0], [0.0, 1.0]),
    ];
    for (out, right) in walls {
        // A point of the wall, set back by `depth`.
        let at = |u: f32, v: f32, depth: f32| {
            [
                out[0] * (1.0 - depth) + right[0] * u,
                v,
                out[1] * (1.0 - depth) + right[1] * u,
            ]
        };
        let flat = |[u0, u1]: [f32; 2], [v0, v1]: [f32; 2], depth: f32| {
            [
                at(u0, v0, depth),
                at(u1, v0, depth),
                at(u1, v1, depth),
                at(u0, v1, depth),
            ]
        };
        for (column, u) in across.windows(2).enumerate() {
            for (row, v) in up.windows(2).enumerate() {
                let (u, v) = ([u[0], u[1]], [v[0], v[1]]);
                // Every other stretch each way is where a window is.
                if column % 2 == 0 || row % 2 == 0 {
                    quad(flat(u, v, 0.0), color);
                    continue;
                }
                let ([u0, u1], [v0, v1], d) = (u, v, RECESS);
                // The four sides of the opening.
                let sides = [
                    [
                        at(u0, v0, 0.0),
                        at(u0, v0, d),
                        at(u0, v1, d),
                        at(u0, v1, 0.0),
                    ],
                    [
                        at(u1, v0, d),
                        at(u1, v0, 0.0),
                        at(u1, v1, 0.0),
                        at(u1, v1, d),
                    ],
                    [
                        at(u0, v0, 0.0),
                        at(u1, v0, 0.0),
                        at(u1, v0, d),
                        at(u0, v0, d),
                    ],
                    [
                        at(u0, v1, d),
                        at(u1, v1, d),
                        at(u1, v1, 0.0),
                        at(u0, v1, 0.0),
                    ],
                ];
                for side in sides {
                    quad(side, color);
                }
                // Four panes with a cross of the wall's color between them.
                let cut = |[a, b]: [f32; 2]| {
                    let (middle, bar) = ((a + b) / 2.0, (b - a) * 0.06);
                    [a, middle - bar, middle + bar, b]
                };
                for (i, pu) in cut(u).windows(2).enumerate() {
                    for (j, pv) in cut(v).windows(2).enumerate() {
                        let pane = if i == 1 || j == 1 { color } else { GLASS_COLOR };
                        quad(flat([pu[0], pu[1]], [pv[0], pv[1]], d), pane);
                    }
                }
            }
        }
    }
    quad(
        [
            [-1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, -1.0],
            [-1.0, 1.0, -1.0],
        ],
        color,
    );
    quad(
        [
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [1.0, -1.0, 1.0],
            [-1.0, -1.0, 1.0],
        ],
        color,
    );
    Ok(Mesh::new(vertices, faces)?)
}

/// The renderer and the buffers it draws into, which move to a background
/// thread for each frame and back.
struct Gpu {
    renderer: GpuMeshRenderer,
    scenery: Scenery,
    target: Option<FrameTarget>,
}

impl Gpu {
    async fn new(scene: Vec<(Mesh, Transform)>, trees: Vec<Tree>) -> Result<Self, String> {
        let mut renderer = GpuMeshRenderer::new_bgra()
            .await
            .map_err(|error| error.to_string())?;
        // The scenery lays grass instead.
        renderer.set_floor_visible(false);
        renderer.set_smoothing(true);
        let meshes: Vec<(&Mesh, &Transform)> = scene.iter().map(|(m, t)| (m, t)).collect();
        renderer
            .set_scene(&meshes)
            .map_err(|error| error.to_string())?;
        let scenery = Scenery::new(&renderer, &trees);
        Ok(Self {
            renderer,
            scenery,
            target: None,
        })
    }

    /// The frame as BGRA pixels, with or without shadows.
    fn draw(
        &mut self,
        camera: &Camera,
        [width, height]: [u32; 2],
        shadows: bool,
        [time, wind, haze]: [f32; 3],
    ) -> Result<Vec<u8>, String> {
        self.renderer.set_shadows_visible(shadows);
        if self
            .target
            .as_ref()
            .is_none_or(|target| target.width() != width || target.height() != height)
        {
            let target = self.renderer.create_frame_target(width, height);
            self.target = Some(target.map_err(|error| error.to_string())?);
        }
        let target = self.target.as_mut().ok_or("No frame target")?;
        let (renderer, scenery) = (&self.renderer, &self.scenery);
        renderer
            .render_scene_into_with(camera, target, |layers| {
                scenery.draw(renderer, layers, [width, height], time, wind, haze);
            })
            .map(|frame| frame.pixels)
            .map_err(|error| error.to_string())
    }
}

struct Walk {
    focus: FocusHandle,
    town: Town,
    walker: Walker,
    /// `None` while starting or drawing.
    gpu: Option<Gpu>,
    problem: Option<String>,
    frames: Frames,
    /// What the last frame asked for was drawn with.
    drawn: Option<(Camera, [u32; 2])>,
    held: HashSet<String>,
    running: bool,
    overhead: bool,
    /// Whether the leaves move, which draws frame after frame.
    windy: bool,
    /// Clouds and leaves are where this long puts them.
    opened: Instant,
    /// How long the last frame took, in milliseconds.
    frame_time: f32,
    pointer: Option<Point<Pixels>>,
    stepped: Instant,
}

impl Walk {
    fn new(town: Town, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let scene: Vec<(Mesh, Transform)> = town.meshes.clone();
        let trees = town.trees.clone();
        cx.spawn(async move |this, cx| {
            let gpu = cx.background_spawn(Gpu::new(scene, trees)).await;
            // The window may be gone by now.
            this.update(cx, |walk, cx| {
                match gpu {
                    Ok(gpu) => walk.gpu = Some(gpu),
                    Err(error) => walk.problem = Some(format!("Could not start: {error}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            focus,
            walker: town.start(),
            town,
            gpu: None,
            problem: None,
            frames: Frames::default(),
            drawn: None,
            held: HashSet::new(),
            running: false,
            overhead: false,
            windy: true,
            opened: Instant::now(),
            frame_time: 0.0,
            pointer: None,
            stepped: Instant::now(),
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        match key {
            "tab" => self.overhead = !self.overhead,
            "r" => self.walker = self.town.start(),
            "g" => self.windy = !self.windy,
            _ => {
                // A first press starts the clock, so no time has passed yet.
                if self.held.is_empty() {
                    self.stepped = Instant::now();
                }
                self.held.insert(key.to_owned());
            }
        }
        cx.notify();
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.held.remove(event.keystroke.key.as_str());
        cx.notify();
    }

    fn drag(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let previous = self.pointer.replace(event.position);
        if let (Some(previous), Some(_)) = (previous, event.pressed_button) {
            let by = event.position - previous;
            self.walker
                .look(by.x.as_f32() * DRAG_TURN, by.y.as_f32() * DRAG_TURN);
            cx.notify();
        }
    }

    /// Moves and turns by what the held keys ask for since the last frame.
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A key let go while another window was in front sends nothing here.
        if !window.is_window_active() {
            self.held.clear();
        }
        let now = Instant::now();
        let seconds = now.duration_since(self.stepped).as_secs_f32().min(0.1);
        self.stepped = now;
        if self.held.is_empty() {
            return;
        }
        let held = |key: &str| f32::from(u8::from(self.held.contains(key)));
        let forward = (held("w") + held("up")).min(1.0) - (held("s") + held("down")).min(1.0);
        let sideways = held("d") - held("a");
        let turn = held("right") - held("left");
        let speed = if self.running { RUN_SPEED } else { WALK_SPEED };
        self.walker.look(turn * TURN_SPEED * seconds, 0.0);
        self.walker
            .walk(forward, sideways, speed * seconds, &self.town.footprints);
        cx.on_next_frame(window, |_, _, cx| cx.notify());
    }

    /// Starts a frame if the view or the window has changed and none is
    /// being drawn.
    fn draw(
        &mut self,
        camera: Camera,
        size: [u32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let moving = self.windy && !self.overhead && window.is_window_active();
        if !moving && self.drawn == Some((camera, size)) {
            return;
        }
        let Some(mut gpu) = self.gpu.take() else {
            return;
        };
        self.drawn = Some((camera, size));
        // From high up the shadows of the flat streets and blocks run
        // together and darken everything.
        let shadows = !self.overhead;
        let air = [
            self.opened.elapsed().as_secs_f32(),
            f32::from(u8::from(moving)),
            f32::from(u8::from(!self.overhead)),
        ];
        let asked = Instant::now();
        cx.spawn_in(window, async move |this, cx| {
            let (gpu, frame) = cx
                .background_spawn(async move {
                    let frame = gpu
                        .draw(&camera, size, shadows, air)
                        .and_then(|pixels| to_image(pixels, size));
                    (gpu, frame)
                })
                .await;
            this.update_in(cx, |walk, window, cx| {
                walk.gpu = Some(gpu);
                walk.frame_time = asked.elapsed().as_secs_f32() * 1000.0;
                match frame {
                    Ok(frame) => {
                        walk.frames.show(frame, window);
                        walk.problem = None;
                    }
                    Err(error) => walk.problem = Some(format!("Frame failed: {error}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The names of the nearest tables in view, over their buildings.
    fn signs(&self, camera: &Camera, [width, height]: [f32; 2]) -> Vec<gpui::Div> {
        let mut near: Vec<(f32, &Building, [f32; 2])> = self
            .town
            .buildings
            .iter()
            .filter_map(|building| {
                let [x, z] = building.middle;
                let away = (x - self.walker.position[0]).hypot(z - self.walker.position[1]);
                let above = [x, building.top + 0.8, z];
                if (!self.overhead && away > SIGN_RANGE) || camera.is_behind_near_plane(above) {
                    return None;
                }
                let at = camera.project_point(above, width, height);
                // The name of a tower close by stays at the top of the window.
                let at = [at[0], at[1].max(24.0)];
                let shown = (0.0..width).contains(&at[0]) && at[1] < height;
                let hidden =
                    || !self.overhead && self.town.hides(self.walker.eye(), above, building);
                (shown && !hidden()).then_some((away, building, at))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter()
            .take(MAX_SIGNS)
            .map(|(_, building, [x, y])| {
                let text = format!("{}  ({})", building.name, building.columns);
                div()
                    .absolute()
                    .left(px(x - text.len() as f32 * 3.3))
                    .top(px(y - 18.0))
                    .px_1()
                    .rounded_sm()
                    .whitespace_nowrap()
                    .bg(rgba(0x07111fc8))
                    .child(text)
            })
            .collect()
    }

    /// Where the walker is among the buildings, and which way they face.
    fn map(&self) -> gpui::Div {
        let town = &self.town;
        let across = (town.max[0] - town.min[0]).max(town.max[1] - town.min[1]) + 8.0;
        let middle = [0, 1].map(|axis| (town.min[axis] + town.max[axis]) / 2.0);
        let place = |at: [f32; 2], dot: f32| {
            let [x, y] = [0, 1].map(|axis| {
                (((at[axis] - middle[axis]) / across + 0.5) * MAP_SIZE - dot / 2.0)
                    .clamp(0.0, MAP_SIZE - dot)
            });
            div().absolute().left(px(x)).top(px(y)).size(px(dot))
        };
        let (sin, cos) = self.walker.heading.sin_cos();
        let ahead = [
            self.walker.position[0] + sin * across * 0.05,
            self.walker.position[1] - cos * across * 0.05,
        ];
        div()
            .absolute()
            .left_3()
            .bottom_3()
            .size(px(MAP_SIZE))
            .bg(rgba(0x07111fd8))
            .border_1()
            .border_color(rgb(0x2f6f8f))
            .children(
                town.parks
                    .iter()
                    .map(|&park| place(park, 7.0).bg(rgba((GRASS_COLOR << 8) | 0xcc))),
            )
            // Under the buildings. Each stretch runs straight across or down.
            .children(town.roads.iter().map(|&[a, b]| {
                let point = |at: [f32; 2]| {
                    [0, 1].map(|axis| {
                        (((at[axis] - middle[axis]) / across + 0.5) * MAP_SIZE).clamp(0.0, MAP_SIZE)
                    })
                };
                let (a, b) = (point(a), point(b));
                div()
                    .absolute()
                    .left(px(a[0].min(b[0])))
                    .top(px(a[1].min(b[1])))
                    .w(px((a[0] - b[0]).abs().max(1.0)))
                    .h(px((a[1] - b[1]).abs().max(1.0)))
                    .bg(rgba((ROAD_COLOR << 8) | 0x99))
            }))
            .children(
                town.buildings
                    .iter()
                    .map(|b| place(b.middle, 4.0).bg(rgb(0x6f8fb5))),
            )
            .child(
                place(self.walker.position, 8.0)
                    .rounded_full()
                    .bg(rgb(0xff5a5f)),
            )
            .child(place(ahead, 4.0).rounded_full().bg(rgb(0xff5a5f)))
    }
}

fn to_image(pixels: Vec<u8>, [width, height]: [u32; 2]) -> Result<Arc<RenderImage>, String> {
    let image = RgbaImage::from_raw(width, height, pixels)
        .ok_or("The rendered frame has the wrong size")?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(image)])))
}

impl Render for Walk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.step(window, cx);
        let viewport = window.viewport_size();
        let logical = [viewport.width.as_f32(), viewport.height.as_f32()];
        let scale = window.scale_factor();
        let physical = logical.map(|value| (value * scale).round().max(1.0));
        let camera = if self.overhead {
            self.town.overhead(physical[0], physical[1])
        } else {
            self.walker.camera(self.town.reach())
        };
        self.draw(camera, physical.map(|value| value as u32), window, cx);
        let mut root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus)
            .bg(rgb(0x07111f))
            .text_color(rgb(0xf2f6ff))
            .text_size(px(12.0))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_modifiers_changed(cx.listener(|walk, event: &ModifiersChangedEvent, _, _| {
                walk.running = event.modifiers.shift;
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|walk, event: &gpui::MouseDownEvent, _, _| {
                    walk.pointer = Some(event.position);
                }),
            )
            .on_mouse_move(cx.listener(Self::drag));
        if let Some(frame) = self.frames.current() {
            root = root.child(
                img(ImageSource::Render(frame))
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(logical[0]))
                    .h(px(logical[1])),
            );
            // The projection scales with the picture, so logical sizes do.
            root = root.children(self.signs(&camera, logical));
        }
        root.child(self.map())
            .child(
                div()
                    .absolute()
                    .right_3()
                    .bottom_3()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(rgba(0x07111fd8))
                    .child(format!(
                        "W A S D walk   Shift run   drag or arrows look   Tab from above   \
                         G wind   R start   {:.0} ms a frame",
                        self.frame_time
                    )),
            )
            .children(
                self.problem
                    .clone()
                    .or_else(|| {
                        self.drawn
                            .is_none()
                            .then(|| "Starting the renderer...".to_owned())
                    })
                    .map(|text| div().absolute().left_3().top_3().child(text)),
            )
    }
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from(DEFAULT_FILE), PathBuf::from);
    let town = Town::of(parse_schema(&read_text(&path, limits::MAX_JSON_BYTES)?)?)?;
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| Walk::new(town, window, cx)),
        );
        cx.spawn(async move |cx| match window.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(error) => {
                eprintln!("Could not open the window: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    Ok(())
}
