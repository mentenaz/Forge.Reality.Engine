// SPDX-License-Identifier: GPL-3.0-or-later

struct Scene {
    view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    // Toward the lamp.
    light: vec4<f32>,
    // x: how many of the steps are on, 1 to 6.
    stage: vec4<f32>,
    // The lamp's own view, for shadows.
    lamp_view: mat4x4<f32>,
    // x: seconds, y: how hard it blows, z: 0 one leaf, 1 the twig, 2 the
    // limb, 3 the tree; w: how much nearer a thing must be to cast a shadow.
    wind: vec4<f32>,
    // Where a leaf's stalk ends, which it flutters about.
    stalk_end: vec4<f32>,
    // Where the limb joins the tree.
    // Across, up and into the screen, for telling where the sky is looked at.
    sky_right: vec4<f32>,
    sky_up: vec4<f32>,
    sky_forward: vec4<f32>,
}

@group(0) @binding(0) var<uniform> scene: Scene;
@group(0) @binding(1) var color_picture: texture_2d<f32>;
@group(0) @binding(2) var detail_picture: texture_2d<f32>;
@group(0) @binding(3) var picture_sampler: sampler;
// The same leaf without brown spots.
@group(0) @binding(4) var clean_color: texture_2d<f32>;
@group(0) @binding(5) var clean_detail: texture_2d<f32>;
@group(0) @binding(6) var shadow_map: texture_depth_2d;
@group(0) @binding(7) var shadow_sampler: sampler_comparison;

struct Corner {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    // One leaf in place: see `Placing`.
    @location(4) across: vec4<f32>,
    @location(5) along: vec4<f32>,
    @location(6) face: vec4<f32>,
    @location(7) place: vec4<f32>,
    @location(8) look: vec4<f32>,
    @location(9) root: vec4<f32>,
    @location(10) bough: vec4<f32>,
}

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) look: vec3<f32>,
}

@vertex
fn leaf_vertex(corner: Corner) -> Varying {
    return place(corner);
}

// How hard the wind is blowing just now: it comes in gusts.
fn gust() -> f32 {
    let t = scene.wind.x;
    return scene.wind.y * (0.6 + 0.4 * sin(t * 0.7) * sin(t * 0.29 + 1.0));
}

// Turns `v` about an axis of length 1.
fn turn(v: vec3<f32>, axis: vec3<f32>, angle: f32) -> vec3<f32> {
    return v * cos(angle) + cross(axis, v) * sin(angle) + axis * dot(axis, v) * (1.0 - cos(angle));
}

// How something is pushed at a time of its own.
fn push(t: f32) -> vec3<f32> {
    return vec3<f32>(
        0.75 * sin(t * 1.7) + 0.35 * sin(t * 3.1 + 1.0),
        -0.35 * sin(t * 1.7 + 0.6),
        0.6 * sin(t * 1.3 + 2.0) + 0.3 * sin(t * 2.6),
    );
}

// The limb bends slowly from where it joins the tree, each in its own time.
fn limb_sway(at: vec3<f32>, bough: vec4<f32>) -> vec3<f32> {
    let out = length(at - bough.xyz) / (24.0 * bough.w);
    let phase = dot(bough.xyz, vec3<f32>(0.9, 0.4, 1.7)) * max(scene.wind.z - 2.0, 0.0);
    return push(scene.wind.x * 0.55 + phase) * out * out * gust() * 0.7 * bough.w;
}

// The whole tree leans a little, more toward the top.
fn trunk_sway(at: vec3<f32>) -> vec3<f32> {
    let up = max(at.y, 0.0) / 40.0;
    return push(scene.wind.x * 0.35 + 1.0) * vec3<f32>(0.7, 0.1, 0.7) * up * up * gust();
}

// A twig bends from where it joins, further the further out; its limb carries
// it, and the trunk the limb. Everything at one place moves alike, so nothing
// comes apart.
fn sway(at: vec3<f32>, root: vec4<f32>, bough: vec4<f32>) -> vec3<f32> {
    let mode = scene.wind.z;
    if mode < 0.5 {
        return at;
    }
    var moved = at;
    // What the limb and trunk are asked about: the wood asks for itself, a
    // twig for the place where it joins.
    var held = at;
    if root.w > 0.0 {
        // On a limb every twig has its own time.
        let phase = dot(root.xyz, vec3<f32>(1.3, 2.1, 0.7)) * min(mode - 1.0, 1.0);
        let out = length(at - root.xyz) / (6.5 * root.w);
        moved += push(scene.wind.x + phase) * out * out * gust() * 0.24 * root.w;
        held = root.xyz;
    }
    if mode > 1.5 && bough.w > 0.0 {
        moved += limb_sway(held, bough);
        held = bough.xyz;
    }
    if mode > 2.5 {
        moved += trunk_sway(held);
    }
    return moved;
}

// The corner of one leaf where it hangs, as the eye or the lamp wants it.
fn place(corner: Corner) -> Varying {
    let width = corner.across.w;
    let size = corner.along.w;
    let axes = mat3x3<f32>(corner.across.xyz, corner.along.xyz, corner.face.xyz);
    // Curled back toward the tip.
    let up = max(corner.position.y + 1.0, 0.0);
    var at = corner.position;
    at.z += corner.face.w * up * up * 0.25;
    var normal = corner.normal;
    normal.y -= normal.z * corner.face.w * up * 0.5;
    var tangent = corner.tangent;
    if corner.uv.x > -1.5 {
        // Each leaf twists and nods on its stalk, in its own time.
        let phase = dot(corner.place.xyz, vec3<f32>(3.1, 5.7, 2.3));
        let t = scene.wind.x;
        let twist = gust() * (0.22 * sin(t * 5.3 + phase) + 0.1 * sin(t * 11.0 + phase * 2.0));
        let nod = gust() * 0.14 * sin(t * 3.9 + phase * 1.7);
        let pivot = scene.stalk_end.xyz;
        let y = vec3<f32>(0.0, 1.0, 0.0);
        let x = vec3<f32>(1.0, 0.0, 0.0);
        at = turn(turn(at - pivot, y, twist), x, nod) + pivot;
        normal = turn(turn(normal, y, twist), x, nod);
        tangent = turn(turn(tangent, y, twist), x, nod);
    }
    var out: Varying;
    out.world = sway(axes * (at * vec3<f32>(width * size, size, size)) + corner.place.xyz, corner.root, corner.bough);
    out.clip = scene.view_projection * vec4<f32>(out.world, 1.0);
    out.normal = axes * (normal / vec3<f32>(width, 1.0, 1.0));
    out.tangent = axes * (tangent * vec3<f32>(width, 1.0, 1.0));
    out.uv = corner.uv;
    out.look = corner.look.xyz;
    return out;
}

// What the lamp sees: how far away the nearest thing is.
struct Cast {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn shadow_vertex(corner: Corner) -> Cast {
    let placed = place(corner);
    var out: Cast;
    out.clip = scene.lamp_view * vec4<f32>(placed.world, 1.0);
    out.uv = placed.uv;
    return out;
}

@fragment
fn shadow_fragment(in: Cast) {
    let alpha = textureSample(color_picture, picture_sampler, in.uv).a;
    if in.uv.x >= -0.5 && alpha < 0.5 {
        discard;
    }
}

// How much of the lamp reaches a place, from 0 to 1.
fn lamp_reaches(world: vec3<f32>) -> f32 {
    let seen = scene.lamp_view * vec4<f32>(world, 1.0);
    let uv = seen.xy * vec2<f32>(0.5, -0.5) + 0.5;
    // Out of the lamp's picture: nothing is in the way.
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || seen.z > 1.0 {
        return 1.0;
    }
    var reached = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = uv + vec2<f32>(f32(x), f32(y)) * (1.3 / 4096.0);
            reached += textureSampleCompareLevel(shadow_map, shadow_sampler, at, seen.z - scene.wind.w);
        }
    }
    return reached / 9.0;
}

// A number from 0 to 1 for a square, worked out in whole numbers so that two
// squares never disagree about the corner they share.
fn chance(square: vec2<i32>) -> f32 {
    var n = u32(square.x) * 0x8da6b343u + u32(square.y) * 0xd8163841u;
    n = (n ^ (n >> 13u)) * 0x5bd1e995u;
    return f32((n ^ (n >> 15u)) & 0xffffu) / 65535.0;
}

fn grain(at: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(at));
    let f = fract(at);
    let s = f * f * (3.0 - 2.0 * f);
    let low = mix(chance(cell), chance(cell + vec2<i32>(1, 0)), s.x);
    let high = mix(chance(cell + vec2<i32>(0, 1)), chance(cell + vec2<i32>(1, 1)), s.x);
    return mix(low, high, s.y);
}

// How high the bark stands, at a turn about the twig and a way along it:
// long ridges, fine grain, and short pale pores lying across.
// `close` is how much of the fine grain and pores to keep, from 0 to 1.
fn bark(turn: f32, along: f32, close: f32) -> vec2<f32> {
    let around = abs(fract(turn) * 2.0 - 1.0) * 9.0;
    let ridges = grain(vec2<f32>(around * 1.3, along * 3.0));
    // Deep furrows, running mostly along the wood and breaking up.
    let wander = grain(vec2<f32>(around * 0.6, along * 2.2)) * 1.6;
    let furrow = 1.0 - smoothstep(0.02, 0.16, abs(grain(vec2<f32>(around * 1.5 + wander, along * 0.9)) - 0.5));
    // And short cracks across, which cut the ridges into plates.
    let crack = 1.0 - smoothstep(0.01, 0.09, abs(grain(vec2<f32>(around * 0.8, along * 5.0 + wander)) - 0.5));
    let fine = grain(vec2<f32>(around * 5.0, along * 22.0));
    let pore = smoothstep(0.72, 0.8, grain(vec2<f32>(around * 1.4, along * 17.0)));
    let kept = mix(0.25, fine * 0.45 + pore * 0.25, close);
    return vec2<f32>(ridges * 0.6 + kept - furrow * 0.6 - crack * 0.3, pore * close);
}

// The sky the way `toward` points.
fn sky_color(toward: vec3<f32>) -> vec3<f32> {
    let up = max(toward.y, 0.0);
    let pale = vec3<f32>(0.55, 0.66, 0.74);
    var color = mix(pale, vec3<f32>(0.13, 0.27, 0.55), pow(up, 0.55));
    // Soft, broad clouds.
    let at = toward.xz / (up + 0.18);
    let turned = mat2x2<f32>(0.8, 0.6, -0.6, 0.8) * at;
    let cloud = grain(at * 1.3) * 0.55 + grain(turned * 3.1) * 0.3 + grain(at * 7.0) * 0.15;
    color = mix(color, vec3<f32>(0.8, 0.82, 0.85), smoothstep(0.52, 0.8, cloud) * smoothstep(0.0, 0.15, up) * 0.7);
    return color;
}

// Grass seen from a distance: patches of green and dry, fading into the sky
// at the horizon.
fn grass(world: vec3<f32>, light: vec3<f32>, reached: f32, stage: i32) -> vec3<f32> {
    var albedo = vec3<f32>(0.075, 0.15, 0.03);
    if stage >= 2 {
        let turned = mat2x2<f32>(0.8, 0.6, -0.6, 0.8) * world.xz;
        let patch_ = grain(world.xz * 0.09) * 0.45 + grain(turned * 0.23) * 0.35 + grain(world.xz * 0.71) * 0.2;
        albedo = mix(vec3<f32>(0.045, 0.11, 0.02), vec3<f32>(0.13, 0.19, 0.04), patch_);
        albedo = mix(albedo, vec3<f32>(0.2, 0.16, 0.06), smoothstep(0.6, 0.9, grain(turned * 0.17 + 9.0) * 0.7 + grain(world.xz * 0.6) * 0.3) * 0.8);
        // Tufts, faded out before they could sparkle.
        let close = 1.0 - smoothstep(30.0, 90.0, length(scene.eye.xyz - world));
        albedo *= 1.0 + (grain(world.xz * 3.2) - 0.5) * 0.9 * close;
        // Bare earth where the roots are.
        albedo = mix(vec3<f32>(0.09, 0.06, 0.035), albedo, smoothstep(2.0, 5.5, length(world.xz) + grain(world.xz * 1.1) * 2.0));
    }
    let sun = vec3<f32>(1.0, 0.93, 0.80) * 2.7;
    let color = albedo * (vec3<f32>(0.36, 0.45, 0.60) + sun * max(light.y, 0.0) * 0.75 * reached);
    let away = length(world.xz - scene.eye.xz);
    return mix(color, sky_color(vec3<f32>(0.0)), smoothstep(90.0, 380.0, away));
}

// From light in a scene to what a screen shows, holding on to the highlights.
fn film(color: vec3<f32>) -> vec3<f32> {
    let c = color * 1.05;
    return clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn leaf_fragment(in: Varying, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let stage = i32(scene.stage.x + 0.5);
    let ground = in.uv.x < -50.0;
    let wood = in.uv.x < -1.5 && !ground;
    let stalk = in.uv.x < -0.5 && !wood;
    let blade = !stalk && !wood && !ground;
    // The pictures are read everywhere: the sampler needs neighbours.
    let spots = in.look.z;
    let paint = mix(
        textureSample(clean_color, picture_sampler, in.uv),
        textureSample(color_picture, picture_sampler, in.uv),
        spots,
    );
    let detail = mix(
        textureSample(clean_detail, picture_sampler, in.uv),
        textureSample(detail_picture, picture_sampler, in.uv),
        spots,
    );
    // How much of the bark's finest grain fits in a pixel: far off it would
    // only sparkle.
    let near_enough = 1.0 - smoothstep(0.012, 0.05, fwidth(in.uv.y));
    var cover = 1.0;
    if blade {
        // Sharpen the outline to about a pixel however near the leaf is.
        cover = clamp((paint.a - 0.5) / max(fwidth(paint.a), 0.0001) + 0.5, 0.0, 1.0);
        if cover <= 0.0 {
            discard;
        }
    }

    let to_eye = normalize(scene.eye.xyz - in.world);
    let light = normalize(scene.light.xyz);
    var flat_normal = normalize(in.normal);
    // The underside of the leaf.
    let under = !front && blade;
    if under {
        flat_normal = -flat_normal;
    }
    // Where to ask about shadows: just off the surface, on the lamp's side.
    let off = flat_normal * select(-0.02, 0.02, dot(flat_normal, light) > 0.0);
    var reached = 1.0;
    if stage >= 6 {
        // A leaf in the way still lets some of the light through.
        reached = mix(0.32, 1.0, lamp_reaches(in.world + off));
    }
    if ground {
        return vec4<f32>(film(grass(in.world, light, reached, stage)), 1.0);
    }
    var normal = flat_normal;
    var rind = vec2<f32>(0.5, 0.0);
    if wood {
        let turn = -in.uv.x - 2.0;
        rind = bark(turn, in.uv.y, near_enough);
        if stage >= 3 {
            let along = normalize(in.tangent);
            let round = cross(flat_normal, along);
            let slope_along = bark(turn, in.uv.y + 0.012, near_enough).x - rind.x;
            let slope_round = bark(turn + 0.008, in.uv.y, near_enough).x - rind.x;
            normal = normalize(flat_normal - along * slope_along * 2.6 - round * slope_round * 2.6);
        }
    }
    if stage >= 3 && blade {
        let tangent = normalize(in.tangent - flat_normal * dot(in.tangent, flat_normal));
        var across = cross(normalize(in.normal), tangent);
        var lean = detail.rg * 2.0 - 1.0;
        // Grooves above are ridges below.
        if under {
            lean = -lean;
        }
        lean *= 0.7;
        let up = sqrt(max(1.0 - dot(lean, lean), 0.05));
        normal = normalize(tangent * lean.x + across * lean.y + flat_normal * up);
    }

    // The one green that the town's renderer would paint a whole face.
    var albedo = vec3<f32>(0.075, 0.23, 0.035);
    var vein = 0.0;
    var dead = 0.0;
    if wood {
        albedo = vec3<f32>(0.095, 0.055, 0.032);
        if stage >= 2 {
            albedo = mix(vec3<f32>(0.035, 0.022, 0.015), vec3<f32>(0.17, 0.115, 0.075), smoothstep(-0.15, 0.85, rind.x));
            albedo = mix(albedo, vec3<f32>(0.24, 0.19, 0.13), rind.y * 0.6);
        }
    } else if stalk {
        albedo = mix(vec3<f32>(0.16, 0.27, 0.05), vec3<f32>(0.22, 0.11, 0.03), in.uv.y);
    } else if stage >= 2 {
        albedo = paint.rgb;
        vein = detail.b;
        dead = detail.a;
        if under {
            // Paler and greyer, the veins standing out.
            albedo = mix(albedo, vec3<f32>(0.24, 0.34, 0.17), 0.55);
            albedo = mix(albedo, vec3<f32>(0.42, 0.50, 0.22), vein * 0.5);
        }
    }
    if !wood {
        // Young leaves are brighter, old ones yellower.
        albedo *= in.look.x;
        albedo = mix(albedo, albedo * vec3<f32>(2.2, 1.35, 0.45), in.look.y);
    }

    let facing = dot(normal, light);
    let sky = mix(vec3<f32>(0.16, 0.13, 0.09), vec3<f32>(0.36, 0.45, 0.60), normal.y * 0.5 + 0.5);
    let sun = vec3<f32>(1.0, 0.93, 0.80) * 2.7;
    var color = albedo * (sky + sun * max(facing, 0.0) * 0.75 * reached);

    if stage >= 4 {
        // The waxy skin's reflection of the lamp; the underside is dull.
        var rough = 0.47 + 0.14 * vein + 0.3 * dead;
        if under {
            rough = 0.68;
        }
        if wood {
            rough = 0.8;
        }
        let half_way = normalize(light + to_eye);
        let a2 = pow(rough, 4.0);
        let nh = max(dot(normal, half_way), 0.0);
        let spread = a2 / max(3.14159 * pow(nh * nh * (a2 - 1.0) + 1.0, 2.0), 0.00001);
        let fresnel = 0.035 + 0.965 * pow(1.0 - max(dot(to_eye, half_way), 0.0), 5.0);
        let seen = max(dot(normal, to_eye), 0.05);
        color += sun * spread * fresnel * max(facing, 0.0) / (4.0 * seen + 0.4) * 0.7 * reached;
        // And of the sky, strongest at a slant.
        let slant = 0.012 + 0.4 * pow(1.0 - seen, 5.0);
        color += sky * slant * (1.0 - rough);
    }

    if stage >= 5 && blade {
        // Light from behind comes through: yellow-green, less through veins
        // and hardly at all through dead patches.
        let behind = max(dot(-flat_normal, light), 0.0);
        let toward_lamp = pow(max(dot(-to_eye, light), 0.0), 4.0);
        let tint = mix(albedo * vec3<f32>(2.4, 2.1, 0.7), vec3<f32>(0.55, 0.62, 0.05), 0.25);
        let passes = (1.0 - 0.8 * vein) * (1.0 - 0.85 * dead);
        color += tint * sun * behind * passes * (0.2 + 0.26 * toward_lamp) * reached;
    }

    return vec4<f32>(film(color), cover);
}

// Behind the leaf: the soft, out of focus look of a garden.

struct Screen {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
}

@vertex
fn back_vertex(@builtin(vertex_index) index: u32) -> Screen {
    let at = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: Screen;
    out.clip = vec4<f32>(at, 0.9999, 1.0);
    out.at = at;
    return out;
}

fn random(n: f32) -> f32 {
    return fract(sin(n * 91.345) * 47453.545);
}

@fragment
fn back_fragment(in: Screen) -> @location(0) vec4<f32> {
    // The tree stands under a sky; the smaller things before a soft garden.
    if scene.wind.z > 2.5 {
        let toward = normalize(scene.sky_forward.xyz + scene.sky_right.xyz * in.at.x + scene.sky_up.xyz * in.at.y);
        return vec4<f32>(film(sky_color(toward)), 1.0);
    }
    var color = mix(vec3<f32>(0.006, 0.012, 0.008), vec3<f32>(0.045, 0.085, 0.085), in.at.y * 0.5 + 0.5);
    for (var i = 0; i < 26; i++) {
        let n = f32(i);
        let centre = vec2<f32>(random(n + 1.0), random(n + 37.0)) * 2.4 - 1.2;
        let size = 0.08 + 0.22 * random(n + 71.0);
        let distance = length((in.at - centre) * vec2<f32>(1.5, 1.0));
        let blob = 1.0 - smoothstep(size * 0.6, size, distance);
        let shade = mix(vec3<f32>(0.03, 0.11, 0.02), vec3<f32>(0.20, 0.26, 0.05), random(n + 113.0));
        color = mix(color, shade, blob * 0.42);
    }
    return vec4<f32>(film(color), 1.0);
}
