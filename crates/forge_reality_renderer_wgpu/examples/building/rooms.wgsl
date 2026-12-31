// SPDX-License-Identifier: GPL-3.0-or-later
// Where the furniture stands in the cottage. The pieces are the furniture
// study's; here they are only placed, clear of the doors as they swing in.

// What a piece is made of is numbered from here, clear of the house's own.
const FURNITURE: u32 = 100u;
const PIECES: u32 = 5u;
// The top of the floorboards, which the pieces stand on.
const BOARDS_TOP: f32 = 0.03;

// Of the piece last found nearest: in x how far it is turned, and where it is.
var<private> on_piece: vec2<f32>;
var<private> piece_at: vec2<f32>;

// Each piece: where it stands as x and z, how far it is turned, and which.
fn standing(which: u32) -> vec4<f32> {
    switch which {
        case 0u: {
            // The fireplace, in the back wall.
            return vec4<f32>(-1.66, -1.55, 0.0, 0.0);
        }
        case 1u: {
            // The coffee table on its rug, before the fire.
            return vec4<f32>(-1.56, -0.43, 0.0, 1.0);
        }
        case 2u: {
            // The armchair, facing the fire.
            return vec4<f32>(-1.55, 0.95, 3.02, 2.0);
        }
        case 3u: {
            // The dining table and its chairs.
            return vec4<f32>(1.5, 0.2, 1.5708, 3.0);
        }
        default: {
            // The bookcase.
            return vec4<f32>(1.72, -1.68, 0.0, 4.0);
        }
    }
}

// The space each takes: half its width, height and depth, about half way up.
fn space(which: u32) -> vec3<f32> {
    switch which {
        case 0u: {
            return vec3<f32>(0.92, 0.98, 0.46);
        }
        case 1u: {
            return vec3<f32>(0.93, 0.36, 0.69);
        }
        case 2u: {
            return vec3<f32>(0.52, 0.66, 0.5);
        }
        case 3u: {
            return vec3<f32>(0.8, 0.53, 0.86);
        }
        default: {
            return vec3<f32>(0.58, 0.96, 0.22);
        }
    }
}

// The study's floor is not used here: the cottage lays its own.
fn floor_colour(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(0.3);
}

fn furnishings(p: vec3<f32>) -> Hit {
    var best = Hit(1.0e3, 0u);
    // All of it is within the room.
    let room = box_of(p, vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(HALF_WIDTH - THICK, 1.1, HALF_DEPTH - THICK), 0.0);
    let margin = select(0.1, 0.4, coarse);
    if room > margin {
        return Hit(room, 0u);
    }
    for (var i = 0u; i < PIECES; i++) {
        let stand = standing(i);
        let q = spun(p - vec3<f32>(stand.x, BOARDS_TOP, stand.y), stand.z);
        let half = space(i);
        let bound = box_of(q, vec3<f32>(0.0, half.y, 0.0), half, 0.0);
        if bound > margin {
            best = nearer(best, bound, 0u);
            continue;
        }
        var found = Hit(1.0e3, 0u);
        switch i {
            case 0u: {
                found = fireplace(found, q);
            }
            case 1u: {
                found = coffee_table(found, q);
            }
            case 2u: {
                found = armchair(found, q);
            }
            case 3u: {
                found = dining_table(found, q);
            }
            default: {
                found = bookcase(found, q);
            }
        }
        if found.away < best.away {
            best = Hit(found.away, found.stuff + FURNITURE);
            on_piece = vec2<f32>(stand.z, 0.0);
            piece_at = stand.xy;
        }
    }
    return best;
}
