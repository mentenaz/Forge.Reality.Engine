// SPDX-License-Identifier: GPL-3.0-or-later
// Roof tiles: fired clay, split slate, cedar and concrete worked out on their
// faces, weathered with age, under a sun with a map of its shadows.

// How many times further than about the cottage things are seen clearly.
override SIGHT: f32 = 1.0;

struct Uniforms {
    // From the world to the screen, and to the sun's map of shadows.
    screen: mat4x4<f32>,
    shadow: mat4x4<f32>,
    eye: vec4<f32>,
    sun: vec4<f32>,
    // In x how weathered, from 0 new to 1 old.
    settings: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: Uniforms;
@group(0) @binding(1) var shadows: texture_depth_2d;
@group(0) @binding(2) var compare: sampler_comparison;

struct Corner {
    @builtin(position) screen: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Where on the tile, and on which tile.
    @location(2) local: vec3<f32>,
    @location(3) color: vec3<f32>,
    @location(4) @interpolate(flat) seed: f32,
    @location(5) @interpolate(flat) material: u32,
};

@vertex
fn tile_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec3<f32>,
    @location(4) material: u32,
    @location(5) right: vec3<f32>,
    @location(6) up: vec3<f32>,
    @location(7) out_way: vec3<f32>,
    @location(8) origin: vec3<f32>,
    @location(9) seed: f32,
) -> Corner {
    let ways = mat3x3<f32>(right, up, out_way);
    let world = ways * position + origin;
    // A tile cut narrower keeps its faces true.
    let squeeze = vec3<f32>(dot(right, right), 1.0, 1.0);
    let turned = ways * (normal / squeeze);
    return Corner(view.screen * vec4<f32>(world, 1.0), world, turned, vec3<f32>(uv, position.z), color, seed, material);
}

@vertex
fn shadow_vertex(
    @location(0) position: vec3<f32>,
    @location(5) right: vec3<f32>,
    @location(6) up: vec3<f32>,
    @location(7) out_way: vec3<f32>,
    @location(8) origin: vec3<f32>,
) -> @builtin(position) vec4<f32> {
    return view.shadow * vec4<f32>(mat3x3<f32>(right, up, out_way) * position + origin, 1.0);
}

fn chance(at: vec2<f32>) -> f32 {
    var p = fract(vec3<f32>(at.xyx) * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

fn grain(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let t = fract(at);
    let s = t * t * (3.0 - 2.0 * t);
    return mix(
        mix(chance(cell), chance(cell + vec2<f32>(1.0, 0.0)), s.x),
        mix(chance(cell + vec2<f32>(0.0, 1.0)), chance(cell + vec2<f32>(1.0, 1.0)), s.x),
        s.y,
    );
}

fn cloudy(at: vec2<f32>) -> f32 {
    return grain(at) * 0.55 + grain(at * 2.13 + 7.1) * 0.3 + grain(at * 4.71 + 3.7) * 0.15;
}

struct Surface {
    color: vec3<f32>,
    // How high the face stands, in metres, for tipping the light.
    height: f32,
    shine: f32,
};

fn surface(corner: Corner) -> Surface {
    let own = vec2<f32>(corner.seed * 91.7, corner.seed * 37.3);
    let q = corner.local.xy + own;
    let color = corner.color;
    switch corner.material {
        case 0u: {
            // Fired clay: each tile its own shade, clouded by the kiln, sandy.
            var clay = color * (0.72 + 0.56 * corner.seed);
            clay = mix(clay, clay * vec3<f32>(0.5, 0.42, 0.45), smoothstep(0.52, 0.8, cloudy(q * 11.0)));
            clay = mix(clay, clay * vec3<f32>(1.35, 1.3, 1.1), smoothstep(0.6, 0.85, cloudy(q * 6.0 + 19.0)));
            let sand = grain(q * 420.0);
            clay *= 0.86 + 0.28 * sand;
            return Surface(clay, 0.0012 * cloudy(q * 60.0) + 0.0004 * sand, 0.06);
        }
        case 1u: {
            // Slate splits in flat flakes, and takes a sheen.
            // Flakes with soft-shouldered edges between them.
            let flake = cloudy(vec2<f32>(q.x * 9.0, q.y * 16.0)) * 5.0;
            let step = (floor(flake) + smoothstep(0.75, 1.0, fract(flake))) / 5.0;
            var slate = color * (0.7 + 0.6 * corner.seed);
            slate = mix(slate, vec3<f32>(0.12, 0.09, 0.12), smoothstep(0.55, 0.75, cloudy(q * 5.0 + 3.0)) * 0.6);
            slate *= 0.9 + 0.18 * step + 0.1 * grain(q * 300.0);
            return Surface(slate, 0.0009 * step + 0.0002 * grain(q * 90.0), 0.28);
        }
        case 2u: {
            // Cedar: grain along the shingle, silvering as it ages.
            let lines = grain(vec2<f32>(q.x * 260.0 + 2.5 * grain(q * 9.0), q.y * 9.0));
            var wood = color * (0.55 + 0.9 * lines) * (0.75 + 0.5 * corner.seed);
            let silver = view.settings.x * smoothstep(0.2, 0.7, cloudy(q * 7.0) + 0.3 * (chance(own) - 0.3));
            wood = mix(wood, vec3<f32>(0.23, 0.22, 0.2) * (0.6 + 0.8 * lines), silver);
            return Surface(wood, 0.0016 * lines, 0.04);
        }
        case 3u: {
            let grit = grain(q * 260.0);
            let stone = color * (0.85 + 0.3 * corner.seed) * (0.75 + 0.5 * grit) * (0.85 + 0.3 * cloudy(q * 8.0));
            return Surface(stone, 0.0011 * grit, 0.05);
        }
        case 4u: {
            let p = corner.world.xz;
            let grass = cloudy(p * 2.3) * 0.6 + grain(p * 45.0) * 0.4;
            return Surface(mix(vec3<f32>(0.035, 0.085, 0.016), vec3<f32>(0.13, 0.23, 0.045), grass), 0.0, 0.0);
        }
        case 5u: {
            let p = corner.world;
            let lines = grain(vec2<f32>((p.x + p.y) * 8.0, (p.z + p.y) * 140.0));
            return Surface(color * (0.75 + 0.5 * lines), 0.0, 0.08);
        }
        case 6u: {
            let p = corner.world.xy + corner.world.zz;
            return Surface(color * (0.92 + 0.12 * cloudy(p * 3.0) + 0.06 * grain(p * 90.0)), 0.003 * grain(p * 22.0), 0.02);
        }
        default: {
            return Surface(color, 0.0, 0.02);
        }
    }
}

// Lichen and moss that settle on an old roof, over whatever lies beneath.
fn weathered(what: Surface, corner: Corner, normal: vec3<f32>) -> Surface {
    let age = view.settings.x;
    var out = what;
    if corner.material > 3u || age <= 0.0 {
        return out;
    }
    // Across the roof, and up its slope, so that nothing is drawn out long.
    let p = vec2<f32>(corner.world.x, (corner.world.y - abs(corner.world.z)) * 0.8);
    // Soot and damp streaking down.
    let streak = grain(vec2<f32>(p.x * 23.0, p.y * 3.0));
    out.color *= 1.0 - age * 0.22 * smoothstep(0.55, 0.9, streak);
    // Pale lichen in small round spots.
    let spots = smoothstep(0.72, 0.77, cloudy(p * 21.0)) * smoothstep(0.5, 0.68, cloudy(p * 2.6 + 5.0));
    out.color = mix(out.color, vec3<f32>(0.36, 0.38, 0.27) * (0.7 + 0.6 * grain(p * 300.0)), spots * age * 0.75);
    // Moss in cushions, little of it until the roof is old.
    let patchy = smoothstep(0.62, 0.74, cloudy(p * 5.0 + 11.0) + 0.14 * grain(p * 60.0) - 0.07);
    let moss = patchy * age * age * smoothstep(0.1, 0.5, normal.y);
    out.color = mix(out.color, mix(vec3<f32>(0.035, 0.07, 0.01), vec3<f32>(0.14, 0.19, 0.03), grain(p * 160.0)), moss);
    out.height += moss * 0.003 * grain(p * 190.0);
    out.shine *= 1.0 - max(moss, spots * age);
    return out;
}

// Tips the normal by how the height changes across the screen.
fn bumped(normal: vec3<f32>, world: vec3<f32>, height: f32) -> vec3<f32> {
    let dx = dpdx(world);
    let dy = dpdy(world);
    let across = cross(dy, normal);
    let along = cross(normal, dx);
    let det = dot(dx, across);
    let slope = sign(det) * (dpdx(height) * across + dpdy(height) * along);
    let tipped = abs(det) * normal - slope;
    if dot(tipped, tipped) < 1e-20 {
        return normal;
    }
    return normalize(tipped);
}

// How much of the sun reaches a place, from the map of what it sees.
fn sunlit(world: vec3<f32>) -> f32 {
    let seen = view.shadow * vec4<f32>(world, 1.0);
    let at = seen.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let beyond = any(at < vec2<f32>(0.0)) || any(at > vec2<f32>(1.0));
    let size = 1.0 / f32(textureDimensions(shadows).x);
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let off = vec2<f32>(f32(x), f32(y)) * size;
            lit += textureSampleCompareLevel(shadows, compare, at + off, seen.z - 0.00012);
        }
    }
    return select(lit / 9.0, 1.0, beyond);
}

fn sky(up: f32) -> vec3<f32> {
    // A house at night gives w of the eye below 0.
    if view.eye.w < 0.0 {
        return vec3<f32>(0.02, 0.03, 0.065);
    }
    return mix(vec3<f32>(0.55, 0.68, 0.85), vec3<f32>(0.16, 0.31, 0.64), pow(clamp(up, 0.0, 1.0), 0.6));
}

@fragment
fn tile_fragment(corner: Corner) -> @location(0) vec4<f32> {
    let ray = normalize(corner.world - view.eye.xyz);
    var flat_normal = normalize(corner.normal);
    if dot(flat_normal, ray) > 0.0 {
        flat_normal = -flat_normal;
    }
    let what = weathered(surface(corner), corner, flat_normal);
    let normal = bumped(flat_normal, corner.world, what.height);
    let sun = view.sun.xyz;
    let lit = sunlit(corner.world + flat_normal * 0.004);
    let direct = max(dot(normal, sun), 0.0) * lit;
    let sky_light = mix(vec3<f32>(0.17, 0.14, 0.1), vec3<f32>(0.3, 0.42, 0.62), normal.y * 0.5 + 0.5);
    var color = what.color * (vec3<f32>(1.55, 1.38, 1.12) * direct + sky_light * 1.1);
    let night = view.eye.w < 0.0;
    if night {
        let sky_night = mix(vec3<f32>(0.012, 0.012, 0.016), vec3<f32>(0.05, 0.075, 0.14), normal.y * 0.5 + 0.5);
        color = what.color * (vec3<f32>(0.16, 0.23, 0.4) * direct + sky_night);
    }
    let half = normalize(sun - ray);
    color += vec3<f32>(1.0, 0.94, 0.82) * what.shine * direct * select(1.0, 0.2, night) * pow(max(dot(normal, half), 0.0), 40.0);
    let away = length(corner.world - view.eye.xyz);
    color = mix(color, sky(0.05), smoothstep(22.0 * SIGHT, 55.0 * SIGHT, away));
    return vec4<f32>(color / (1.0 + color * 0.22) * 1.12, 1.0);
}

struct Behind {
    @builtin(position) screen: vec4<f32>,
    @location(0) at: vec2<f32>,
};

@vertex
fn sky_vertex(@builtin(vertex_index) vertex: u32) -> Behind {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u)) * 2.0 - 1.0;
    return Behind(vec4<f32>(corner, 1.0, 1.0), corner);
}

@fragment
fn sky_fragment(behind: Behind) -> @location(0) vec4<f32> {
    let color = sky(behind.at.y * 0.5 + 0.2);
    return vec4<f32>(color / (1.0 + color * 0.22) * 1.12, 1.0);
}
