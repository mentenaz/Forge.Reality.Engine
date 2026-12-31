// SPDX-License-Identifier: GPL-3.0-or-later
// Paving stones: a fine grid raised by its picture of heights, lit by the
// sun and the sky, with the shadows its own relief throws.

struct View {
    view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    // Toward the sun.
    light: vec4<f32>,
    // The stage, then the reach of the picture, its lowest and highest height.
    stage: vec4<f32>,
    // For the background: what a pixel looks toward.
    sky_right: vec4<f32>,
    sky_up: vec4<f32>,
    sky_forward: vec4<f32>,
    // Squares along each side of the grid, which smaller copy of the heights
    // tells how high the ground stands round a point, how far apart the steps
    // toward the sun begin, and 1 with a road or 2 with a park path.
    detail: vec4<f32>,
    // Seconds gone by, and how hard it blows: 0 is still, 1 a breeze.
    wind: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var color_new: texture_2d<f32>;
@group(0) @binding(2) var relief_new: texture_2d<f32>;
@group(0) @binding(3) var color_old: texture_2d<f32>;
@group(0) @binding(4) var relief_old: texture_2d<f32>;
@group(0) @binding(5) var smoother: sampler;

// Where the kerb's upright face begins and ends, as the pictures have it.
const FACE_FROM: f32 = 0.8;
const FACE_TO: f32 = 0.84;

// How far down the cut sides of the block go.
fn floor_level() -> f32 {
    return view.stage.z - 0.07;
}

fn height_of(stored: f32) -> f32 {
    return mix(view.stage.z, view.stage.w, stored);
}

fn relief_at(uv: vec2<f32>, level: f32) -> vec4<f32> {
    if view.stage.x < 5.0 {
        return textureSampleLevel(relief_new, smoother, uv, level);
    }
    return textureSampleLevel(relief_old, smoother, uv, level);
}

fn uv_of(at: vec2<f32>) -> vec2<f32> {
    return at / (2.0 * view.stage.y) + 0.5;
}

struct Drawn {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    // 1 on the cut sides of the block.
    @location(1) side: f32,
};

// The six corners of a square from 0 to 1, turning the right way seen from
// above.
fn square(index: u32) -> vec2<f32> {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(1.0, 0.0),
    );
    return corners[index];
}

@vertex
fn stone_vertex(@builtin(vertex_index) index: u32) -> Drawn {
    let reach = view.stage.y;
    let grid = u32(view.detail.x);
    let corner = square(index % 6u);
    let number = index / 6u;
    var at: vec2<f32>;
    var side = 0.0;
    var down = false;
    if number < grid * grid {
        let cell = vec2<f32>(f32(number % grid), f32(number / grid));
        at = ((cell + corner) / f32(grid) * 2.0 - 1.0) * reach;
    } else {
        // Then the four sides, down from the edge of the grid.
        let edge = (number - grid * grid) / grid;
        let along = ((f32((number - grid * grid) % grid) + corner.x) / f32(grid) * 2.0 - 1.0) * reach;
        var places = array<vec2<f32>, 4>(
            vec2<f32>(along, reach), vec2<f32>(reach, -along),
            vec2<f32>(-along, -reach), vec2<f32>(-reach, along),
        );
        at = places[edge];
        side = 1.0;
        down = corner.y > 0.5;
    }
    var height = 0.0;
    if view.stage.x >= 3.0 {
        height = height_of(relief_at(uv_of(at), 0.0).a);
    }
    if down {
        height = floor_level();
    }
    var out: Drawn;
    out.world = vec3<f32>(at.x, height, at.y);
    out.position = view.view_projection * vec4<f32>(out.world, 1.0);
    out.side = side;
    return out;
}

// How much of the sun gets past the relief to a point, found by walking toward
// the sun across the heights.
fn sunlit(at: vec3<f32>) -> f32 {
    let sun = view.light.xyz;
    let flat_length = max(length(sun.xz), 0.001);
    let toward = sun.xz / flat_length;
    let climb = sun.y / flat_length;
    var lit = 1.0;
    for (var i = 1; i <= 40; i++) {
        // Short steps close by, for fine relief, and longer ones further out.
        let far = view.detail.z * f32(i) * (1.0 + f32(i) * 0.05);
        let there = at.xz + toward * far;
        let ground = height_of(relief_at(uv_of(there), 0.0).a);
        let over = at.y + 0.0004 + climb * far - ground;
        lit = min(lit, clamp(0.5 + over / (far * 0.12), 0.0, 1.0));
    }
    return lit;
}

fn soil_chance(cell: vec2<i32>) -> f32 {
    var n = u32(cell.x) * 0x8da6b343u + u32(cell.y) * 0xd8163841u;
    n = (n ^ (n >> 13u)) * 0x5bd1e995u;
    return f32((n ^ (n >> 15u)) & 0xffffu) / 65535.0;
}

fn soil_noise(at: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(at));
    let f = fract(at);
    let s = f * f * (3.0 - 2.0 * f);
    let low = mix(soil_chance(cell), soil_chance(cell + vec2<i32>(1, 0)), s.x);
    let high = mix(soil_chance(cell + vec2<i32>(0, 1)), soil_chance(cell + vec2<i32>(1, 1)), s.x);
    return mix(low, high, s.y);
}

fn film(color: vec3<f32>) -> vec3<f32> {
    let c = color * 1.05;
    return clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn stone_fragment(in: Drawn) -> @location(0) vec4<f32> {
    let stage = view.stage.x;
    let sun = vec3<f32>(1.0, 0.93, 0.80) * 2.9;
    let sky = vec3<f32>(0.36, 0.45, 0.62) * 0.8;
    let toward_sun = view.light.xyz;
    let uv = uv_of(in.world.xz);
    // The pictures are painted from above and so have nothing for the kerb's
    // face: it borrows from the kerb's top, as if folded down from it.
    let road = view.detail.w > 0.5 && view.detail.w < 1.5;
    let park = view.detail.w > 1.5;
    let face = road && in.world.z > FACE_FROM && in.world.z < FACE_TO && stage >= 3.0;
    let painted = select(in.world.xz, vec2<f32>(in.world.x, FACE_FROM - 0.04 + in.world.y), face);
    let color_old_here = textureSample(color_old, smoother, uv_of(painted));
    let color_new_here = textureSample(color_new, smoother, uv_of(painted));
    let relief_old_here = textureSample(relief_old, smoother, uv);
    let relief_new_here = textureSample(relief_new, smoother, uv);
    var picture = color_new_here;
    var relief = relief_new_here;
    if stage >= 5.0 {
        picture = color_old_here;
        relief = relief_old_here;
    }

    var normal = vec3<f32>(0.0, 1.0, 0.0);
    if stage >= 3.0 {
        let across = relief.r * 2.0 - 1.0;
        let along = relief.g * 2.0 - 1.0;
        normal = normalize(vec3<f32>(across, relief.b * 2.0 - 1.0, along));
    }

    if in.side > 0.5 {
        // The cut through the bed the stones lie on.
        let at = vec2<f32>(in.world.x + in.world.z, in.world.y);
        // Each size of lump turned, so that no squares line up.
        let turn = mat2x2<f32>(0.8, 0.6, -0.6, 0.8);
        let lumps = soil_noise(turn * at * 25.0) * 0.45 + soil_noise(turn * turn * at * 80.0) * 0.3
            + soil_noise(at * 260.0) * 0.25;
        var soil = mix(vec3<f32>(0.02, 0.014, 0.01), vec3<f32>(0.19, 0.14, 0.095), smoothstep(0.25, 0.75, lumps));
        // Darker lower down, and pale grit here and there.
        soil *= 0.6 + 0.4 * smoothstep(floor_level(), 0.0, in.world.y);
        soil = mix(soil, vec3<f32>(0.21, 0.18, 0.14), smoothstep(0.8, 0.9, soil_noise(turn * at * 110.0 + 7.0)));
        return vec4<f32>(film(soil), 1.0);
    }

    // The one grey the town paints its blocks.
    var albedo = vec3<f32>(0.27, 0.30, 0.38);
    if road && in.world.z > FACE_TO {
        // And the darker one of its streets.
        albedo = vec3<f32>(0.042, 0.05, 0.072);
    }
    if park {
        // Its green, and the sand of its path.
        albedo = vec3<f32>(0.05, 0.20, 0.072);
        if abs(in.world.x - path_middle(in.world.z)) < PATH_HALF + PATH_BRICK {
            albedo = vec3<f32>(0.48, 0.40, 0.26);
        }
    }
    if stage >= 2.0 {
        albedo = picture.rgb;
    }
    if face && stage >= 5.0 {
        // Grime splashed up from the gutter.
        albedo *= mix(0.45, 1.0, smoothstep(-0.2, -0.07, in.world.y));
    }

    var shade = 1.0;
    var open = 1.0;
    if stage >= 6.0 {
        shade = sunlit(in.world);
        // Hollows see less of the sky than what stands round them.
        let around = height_of(relief_at(uv, view.detail.y).a);
        open = clamp(1.0 + (in.world.y - around) * 38.0, 0.35, 1.1);
    }

    let facing = max(dot(normal, toward_sun), 0.0);
    let up = 0.5 + 0.5 * normal.y;
    var color = albedo * (sky * up * open + sun * facing * shade * 0.55);

    if stage >= 4.0 {
        let rough = picture.a;
        let toward_eye = normalize(view.eye.xyz - in.world);
        let halfway = normalize(toward_eye + toward_sun);
        let sharp = exp2((1.0 - rough) * 9.0 + 1.0);
        let gleam = pow(max(dot(normal, halfway), 0.0), sharp) * (sharp + 8.0) / 25.0;
        let graze = 0.04 + 0.96 * pow(1.0 - max(dot(toward_eye, halfway), 0.0), 5.0);
        color += sun * facing * shade * gleam * graze;
        // And a little of the sky, seen at a slant.
        let slant = pow(1.0 - max(dot(toward_eye, normal), 0.0), 5.0);
        color += sky * slant * (1.0 - rough) * 0.8 * open;
        // Still water shows the sky.
        let water = 1.0 - smoothstep(0.04, 0.12, rough);
        if water > 0.0 {
            // The wind ruffles it.
            let t = view.wind.x;
            let ruffle = vec2<f32>(
                sin(in.world.x * 70.0 - t * 7.0 + sin(in.world.z * 31.0)) + sin(in.world.z * 53.0 + t * 4.3),
                sin(in.world.z * 61.0 - t * 5.0 + sin(in.world.x * 43.0)),
            ) * 0.012 * view.wind.y * gust(in.world.xz);
            let mirrored = reflect(-toward_eye, normalize(vec3<f32>(ruffle.x, 1.0, ruffle.y)));
            let clouds = smoothstep(0.45, 0.75, soil_noise(mirrored.xz / (mirrored.y + 0.25) * 6.0));
            let above = mix(vec3<f32>(0.16, 0.28, 0.55), vec3<f32>(0.75, 0.78, 0.82), clouds);
            let shine = 0.14 + 0.86 * pow(1.0 - max(toward_eye.y, 0.0), 4.0);
            color = mix(color, above, water * shine);
        }
    }
    return vec4<f32>(film(color), 1.0);
}

// The park path, as its picture has it.
const PATH_HALF: f32 = 0.78;
const PATH_BRICK: f32 = 0.17;

fn path_middle(along: f32) -> f32 {
    return 0.34 * sin(along * 0.95 + 0.4);
}

// Tufts and their blades, as the program draws them; past the last blade come
// the daisies, and past those the leaves the wind carries.
const TUFTS: u32 = 9000u;
const BLADES: u32 = 16u;
const DAISIES: u32 = 220u;

// The way the wind goes.
const DOWNWIND: vec2<f32> = vec2<f32>(0.95, 0.31);

// How hard it is blowing at a place just now: gusts that travel downwind.
fn gust(at: vec2<f32>) -> f32 {
    let along = dot(at, DOWNWIND);
    let across = dot(at, vec2<f32>(-DOWNWIND.y, DOWNWIND.x));
    let t = view.wind.x;
    return max(0.55 + 0.5 * sin(t * 1.9 - along * 1.6 + sin(across * 1.3))
        + 0.3 * sin(t * 3.7 - along * 3.4 + across * 1.9), 0.0);
}

fn pick(number: u32, salt: i32) -> f32 {
    return soil_chance(vec2<i32>(i32(number), salt));
}

struct Blade {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Across and along a blade or petal.
    @location(2) uv: vec2<f32>,
    // Its own dryness, and what it is: 0 grass, 1 petal, 2 the middle of a
    // daisy, 3 its stem.
    @location(3) own: vec2<f32>,
};

// A dry leaf tumbling along the ground with the wind.
fn leaf_vertex(index: u32, number: u32) -> Blade {
    let reach = view.stage.y;
    let time = view.wind.x;
    let strength = view.wind.y;
    let speed = (0.25 + 0.5 * pick(number, 40)) * strength;
    // Across the square and round again.
    let start = vec2<f32>(pick(number, 41), pick(number, 42)) * 2.0 - 1.0;
    var at = start * reach + DOWNWIND * speed * time;
    at += vec2<f32>(-DOWNWIND.y, DOWNWIND.x) * sin(time * 1.7 + pick(number, 43) * 6.0) * 0.16;
    at = (fract(at / (2.0 * reach) + 0.5) - 0.5) * 2.0 * reach;

    // What it blows over: the road lies low, and grass holds it high.
    var ground = 0.012;
    if view.detail.w > 0.5 && view.detail.w < 1.5 && at.y > FACE_TO {
        ground = -0.18;
    }
    if view.detail.w > 1.5 && abs(at.x - path_middle(at.y)) > PATH_HALF + PATH_BRICK {
        ground = 0.13;
    }
    // Lifted in hops by the gusts, and turning over as it goes.
    let phase = time * (3.0 + 3.0 * pick(number, 44)) + pick(number, 45) * 6.2832;
    let hop = max(sin(phase * 0.5), 0.0) * max(gust(at) - 0.45, 0.0) * strength * 0.22;
    let spin = phase * (0.6 + pick(number, 46));
    let roll = sin(phase) * 1.3 * min(hop * 14.0, 1.0);
    let along = vec3<f32>(cos(spin), 0.0, sin(spin));
    let side = vec3<f32>(-along.z * cos(roll), sin(roll), along.x * cos(roll));
    let half = 0.045 + 0.035 * pick(number, 47);
    let corner = square(index);
    let flat = corner * 2.0 - 1.0;
    let lift = abs(sin(roll)) * half * 0.6;

    var out: Blade;
    out.world = vec3<f32>(at.x, ground + hop + lift, at.y)
        + along * flat.y * half + side * flat.x * half * 0.62;
    out.normal = normalize(cross(side, along));
    out.uv = corner;
    out.own = vec2<f32>(pick(number, 48), 4.0);
    out.position = view.view_projection * vec4<f32>(out.world, 1.0);
    return out;
}

// A daisy: a stem, a ring of petals and a domed yellow middle.
const PETALS: u32 = 15u;

fn daisy_vertex(index: u32, number: u32) -> Blade {
    let reach = view.stage.y;
    // A few grow near one another, each with its own place.
    let cluster = number / 6u;
    let around = pick(number, 20) * 6.2832;
    let root = (vec2<f32>(pick(cluster, 21), pick(cluster, 22)) * 2.0 - 1.0) * reach
        + vec2<f32>(cos(around), sin(around)) * (0.05 + 0.22 * sqrt(pick(number, 23)));
    let off = abs(root.x - path_middle(root.y)) - PATH_HALF - PATH_BRICK;
    let gone = off < 0.06 || max(abs(root.x), abs(root.y)) > reach - 0.05;

    let size = 0.024 + 0.012 * pick(number, 24);
    let height = 0.095 + pick(number, 25) * 0.055;
    // The stalk gives and the head rides with it.
    let push = view.wind.y * (0.3 * gust(root) + 0.05 * sin(view.wind.x * 6.0 + pick(number, 31) * 6.0));
    let head = vec3<f32>(root.x + DOWNWIND.x * push * height, height * (1.0 - 0.3 * push * push), root.y + DOWNWIND.y * push * height);
    // Nodding a little, each its own way.
    let up = normalize(vec3<f32>(pick(number, 26) - 0.5, 1.6, pick(number, 27) - 0.3));
    let first = normalize(cross(up, vec3<f32>(0.0, 0.0, 1.0)));
    let second = cross(up, first);

    var out: Blade;
    var world: vec3<f32>;
    var kind = 1.0;
    out.normal = up;
    out.uv = vec2<f32>(0.5);
    if index < PETALS * 6u {
        let petal = index / 6u;
        let corner = square(index % 6u);
        let angle = (f32(petal) + (pick(number * PETALS + petal, 28) - 0.5) * 0.7) / f32(PETALS) * 6.2832;
        let along = first * cos(angle) + second * sin(angle);
        let side = cross(up, along);
        let v = corner.y;
        let long = size * (0.85 + 0.3 * pick(number * PETALS + petal, 29));
        // Raised from the middle, then drooping at the tip.
        let lift = v * (1.0 - v) * 0.45 - v * v * 0.16;
        world = head + along * long * (0.18 + 0.95 * v) + side * (corner.x - 0.5) * size * 0.36 + up * size * lift;
        out.uv = corner;
        out.normal = normalize(up + along * (v - 0.5) * 0.5);
    } else if index < PETALS * 6u + 24u {
        kind = 2.0;
        let slice = (index - PETALS * 6u) / 3u;
        let point = (index - PETALS * 6u) % 3u;
        var rise = 0.3;
        var out_to = vec3<f32>(0.0);
        if point > 0u {
            let angle = f32(slice + point - 1u) / 8.0 * 6.2832;
            out_to = first * cos(angle) + second * sin(angle);
            rise = 0.08;
        }
        world = head + out_to * size * 0.34 + up * size * rise;
        out.normal = normalize(up + out_to * 0.9);
    } else {
        kind = 3.0;
        let corner = square(index - PETALS * 6u - 24u);
        let toward = view.eye.xyz - head;
        let side = normalize(vec3<f32>(-toward.z, 0.0, toward.x));
        let foot = vec3<f32>(root.x, -0.006, root.y);
        world = mix(foot, head, corner.y) + side * (corner.x - 0.5) * 0.005;
        out.normal = normalize(vec3<f32>(toward.x, 0.0, toward.z));
    }
    out.world = world;
    out.own = vec2<f32>(pick(number, 30), kind);
    out.position = view.view_projection * vec4<f32>(world, 1.0);
    if gone {
        out.position = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return out;
}

@vertex
fn grass_vertex(@builtin(vertex_index) index: u32, @builtin(instance_index) number: u32) -> Blade {
    if number >= TUFTS * BLADES + DAISIES {
        return leaf_vertex(index, number - TUFTS * BLADES - DAISIES);
    }
    if number >= TUFTS * BLADES {
        return daisy_vertex(index, number - TUFTS * BLADES);
    }
    let reach = view.stage.y;
    let tuft = number / BLADES;
    var root = (vec2<f32>(pick(tuft, 1), pick(tuft, 2)) * 2.0 - 1.0) * reach;
    var turn = pick(number, 3) * 6.2832;
    root += vec2<f32>(cos(turn), sin(turn)) * sqrt(pick(number, 4)) * 0.085;
    let off = abs(root.x - path_middle(root.y)) - PATH_HALF - PATH_BRICK;
    let gone = off < pick(number, 5) * 0.035 || max(abs(root.x), abs(root.y)) > reach - 0.01;

    var out: Blade;
    let corner = square(index % 6u);
    // Each leans out from its tuft, more the higher up it is.
    turn += (pick(number, 7) - 0.5) * 1.6;
    let lean = vec2<f32>(cos(turn), sin(turn));
    // Shorter by the path, where it is trodden.
    let tall = (0.055 + 0.12 * pick(number, 8) * pick(tuft, 9) + 0.03 * pick(tuft, 10))
        * (0.55 + 0.45 * smoothstep(0.0, 0.3, off));
    let bend = 0.25 + 0.75 * pick(number, 11);
    let t = (f32(index / 6u) + corner.y) / 3.0;
    let wide = 0.0075 * (1.0 - t * t * 0.92);
    let across = vec2<f32>(-lean.y, lean.x) * (corner.x - 0.5) * 2.0 * wide;
    let out_by = tall * bend * t * t * 0.8;
    let up = tall * t * (1.0 - 0.35 * bend * t);
    // The wind bends it, the tip furthest, and sets it trembling.
    let push = view.wind.y * (0.55 * gust(root) + 0.07 * sin(view.wind.x * 9.0 + f32(number) * 1.7));
    let blown = DOWNWIND * tall * push * t * t;
    let world = vec3<f32>(
        root.x + lean.x * out_by + across.x + blown.x,
        up * (1.0 - 0.28 * push * push * t) - 0.008,
        root.y + lean.y * out_by + across.y + blown.y,
    );
    out.uv = vec2<f32>(corner.x, t);
    out.normal = normalize(vec3<f32>(-lean.x * (1.0 - 0.6 * bend * t), bend * t * 1.4 + 0.25, -lean.y * (1.0 - 0.6 * bend * t)));
    out.world = world;
    out.own = vec2<f32>(pick(tuft, 12) * 0.7 + pick(number, 13) * 0.3, 0.0);
    out.position = view.view_projection * vec4<f32>(world, 1.0);
    if gone {
        out.position = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return out;
}

@fragment
fn grass_fragment(in: Blade) -> @location(0) vec4<f32> {
    let sun = vec3<f32>(1.0, 0.93, 0.80) * 2.9;
    let sky = vec3<f32>(0.36, 0.45, 0.62) * 0.8;
    let toward_sun = view.light.xyz;
    let toward_eye = normalize(view.eye.xyz - in.world);
    var normal = normalize(in.normal);
    if dot(normal, toward_eye) < 0.0 {
        normal = -normal;
    }
    let textured = view.stage.x >= 2.0;
    if in.own.y > 0.5 {
        let facing = max(dot(normal, toward_sun), 0.0);
        var albedo = vec3<f32>(0.035, 0.09, 0.012);
        if in.own.y > 3.5 {
            // Pointed at both ends, with a rib down the middle.
            let at = in.uv * 2.0 - 1.0;
            if abs(at.x) > (1.0 - at.y * at.y) * (0.9 - 0.15 * at.y) {
                discard;
            }
            albedo = mix(vec3<f32>(0.36, 0.25, 0.05), vec3<f32>(0.20, 0.09, 0.025), in.own.x);
            albedo *= 0.7 + 0.6 * soil_noise(in.uv * 9.0 + in.own.x * 40.0);
            albedo *= 1.0 + 0.6 * (1.0 - smoothstep(0.02, 0.1, abs(at.x)));
        } else if in.own.y < 1.5 {
            // Rounded at both ends, white with a faint crease, some blushed
            // pink at the tip.
            let at = in.uv * 2.0 - 1.0;
            if at.x * at.x + pow(abs(at.y), 4.0) > 1.0 {
                discard;
            }
            albedo = vec3<f32>(0.72, 0.72, 0.68) * (0.72 + 0.28 * smoothstep(0.0, 0.45, in.uv.y));
            albedo *= 0.9 + 0.1 * smoothstep(0.0, 0.25, abs(at.x));
            albedo = mix(albedo, vec3<f32>(0.62, 0.22, 0.28), smoothstep(0.65, 1.0, in.uv.y) * step(0.7, in.own.x));
        } else if in.own.y < 2.5 {
            // Packed with tiny florets.
            let fleck = soil_noise(in.world.xz * 900.0);
            albedo = mix(vec3<f32>(0.55, 0.26, 0.005), vec3<f32>(0.85, 0.62, 0.02), fleck);
        }
        let color = albedo * (sky * 0.9 + sun * (facing * 0.34 + 0.06));
        return vec4<f32>(film(color), 1.0);
    }
    let t = in.uv.y;
    var albedo = mix(vec3<f32>(0.02, 0.055, 0.008), vec3<f32>(0.14, 0.27, 0.035), t);
    // Some tufts are drier and yellower.
    albedo = mix(albedo, vec3<f32>(0.30, 0.25, 0.07) * (0.35 + 0.65 * t), smoothstep(0.62, 0.9, in.own.x));
    if textured {
        // A paler rib down the middle.
        albedo *= 1.0 + 0.35 * (1.0 - smoothstep(0.05, 0.2, abs(in.uv.x - 0.5)));
    }
    // Little light reaches down among the blades.
    let open = 0.3 + 0.7 * t;
    let facing = max(dot(normal, toward_sun), 0.0);
    // And some comes through them.
    let through = max(dot(-toward_eye, toward_sun), 0.0) * 0.5 + 0.18;
    var color = albedo * (sky * open + sun * (facing * 0.45 + through) * open);
    if view.stage.x >= 4.0 {
        let halfway = normalize(toward_eye + toward_sun);
        color += sun * pow(max(dot(normal, halfway), 0.0), 40.0) * 0.035 * t;
    }
    return vec4<f32>(film(color), 1.0);
}

@vertex
fn back_vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    var corners = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    return vec4<f32>(corners[index], 1.0, 1.0);
}

struct Screen {
    @builtin(position) position: vec4<f32>,
};

@fragment
fn back_fragment(in: Screen) -> @location(0) vec4<f32> {
    let fade = clamp(in.position.y * view.sky_forward.w, 0.0, 1.0);
    return vec4<f32>(mix(vec3<f32>(0.09, 0.10, 0.12), vec3<f32>(0.015, 0.015, 0.018), fade), 1.0);
}
