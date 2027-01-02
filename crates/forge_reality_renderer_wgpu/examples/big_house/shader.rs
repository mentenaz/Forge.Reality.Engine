// SPDX-License-Identifier: GPL-3.0-or-later
//! The cottage's shader, told about the big house instead.

use std::fmt::Write as _;

use crate::plan::{
    DOOR_HIGH, FITTINGS, Fill, HOUSE, LIGHTS, RISE, ROAD, ROOMS, STREET_LAMPS, WALLS, WICKS,
};
use crate::shapes::V;

fn list(into: &mut String, name: &str, kind: &str, entries: impl Iterator<Item = String>) {
    let entries: Vec<String> = entries.collect();
    // Writing to a String cannot fail.
    let _ = writeln!(
        into,
        "const {name} = array<{kind}, {}>(\n    {},\n);",
        entries.len(),
        entries.join(",\n    ")
    );
}

fn place([x, y, z]: V) -> String {
    format!("vec3<f32>({x:?}, {y:?}, {z:?})")
}

/// The whole shader: the cottage's, the big house's answers to it, and the
/// lists those read.
pub fn source() -> String {
    let mut all = String::from(include_str!("../building_triangles/cottage.wgsl"));
    all.push_str(include_str!("rooms.wgsl"));
    let [_, right, _, _] = HOUSE;
    let _ = writeln!(all, "const RISE: f32 = {RISE:?};");
    let _ = writeln!(all, "const HOUSE_RIGHT: f32 = {right:?};");
    list(
        &mut all,
        "ROOM_FLOORS",
        "vec4<f32>",
        ROOMS.iter().map(|r| {
            let [a, b, c, d] = r.floor;
            format!("vec4<f32>({a:?}, {b:?}, {c:?}, {d:?})")
        }),
    );
    list(
        &mut all,
        "ROOM_LAMPS",
        "vec3<f32>",
        ROOMS.iter().map(|r| {
            let rise = if r.name == "garage" { 0.0 } else { RISE };
            place([r.lamp[0], 2.05 + rise, r.lamp[1]])
        }),
    );
    list(
        &mut all,
        "LIGHTS",
        "vec3<f32>",
        LIGHTS.iter().map(|&l| place(l)),
    );
    let room = |name: &str| ROOMS.iter().position(|r| r.name == name).unwrap_or(0);
    list(
        &mut all,
        "FITTINGS",
        "vec4<f32>",
        FITTINGS.iter().map(|&(name, [x, z])| {
            let r = room(name);
            let y = if name == "garage" { 2.3 } else { 2.3 + RISE };
            format!("vec4<f32>({x:?}, {y:?}, {z:?}, {r}.0)")
        }),
    );
    list(
        &mut all,
        "WICKS",
        "vec3<f32>",
        WICKS.iter().map(|&w| place(w)),
    );
    for name in ["passage", "entry"] {
        let at = room(name);
        let _ = writeln!(all, "const {}: i32 = {at};", name.to_uppercase());
    }
    list(
        &mut all,
        "STREET_LAMPS",
        "vec3<f32>",
        STREET_LAMPS.iter().map(|&l| place(l)),
    );
    let _ = writeln!(
        all,
        "const STREET_LAMP_COUNT: i32 = {};",
        STREET_LAMPS.len()
    );
    let [near, far] = ROAD;
    let _ = writeln!(all, "const ROAD: vec2<f32> = vec2<f32>({near:?}, {far:?});");
    let windows: Vec<V> = WALLS
        .iter()
        .flat_map(|wall| {
            wall.holes
                .iter()
                .filter(|h| h.fill == Fill::Window)
                .map(move |h| {
                    let y = (h.low + DOOR_HIGH) / 2.0;
                    let [x, z] = if wall.along_x {
                        [h.at, wall.at]
                    } else {
                        [wall.at, h.at]
                    };
                    // The garage's window stays down with it.
                    let rise = if x > HOUSE[1] { 0.0 } else { RISE };
                    [x, y + rise, z]
                })
        })
        .collect();
    list(
        &mut all,
        "WINDOWS",
        "vec3<f32>",
        windows.iter().map(|&w| place(w)),
    );
    let _ = writeln!(
        all,
        "const FITTING_COUNT: i32 = {};\nconst ROOM_COUNT: i32 = {};\nconst LIGHT_COUNT: i32 = {};\nconst WINDOW_COUNT: i32 = {};",
        FITTINGS.len(),
        ROOMS.len(),
        LIGHTS.len(),
        windows.len()
    );
    all
}

#[cfg(test)]
mod tests {
    use super::source;

    // There is no GPU in the tests, so the shader is checked on its own.
    #[test]
    fn the_shader_is_valid() -> Result<(), String> {
        let shader = source();
        let module =
            naga::front::wgsl::parse_str(&shader).map_err(|error| error.emit_to_string(&shader))?;
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .map_err(|error| error.emit_to_string(&shader))?;
        Ok(())
    }
}
