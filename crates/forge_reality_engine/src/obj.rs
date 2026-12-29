// SPDX-License-Identifier: GPL-3.0-or-later
use crate::limits::{self, LimitExceeded, check};
use crate::{InvalidMeshFace, Mesh, MeshFace};

const DEFAULT_FACE_COLOR: u32 = 0x5b85bb;

/// Why an OBJ file could not be imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjParseError {
    /// A line could not be understood.
    InvalidLine {
        /// The line number, counting from 1.
        line: usize,
        /// What was wrong with it.
        message: &'static str,
    },
    /// The faces do not make a valid mesh.
    InvalidMesh(InvalidMeshFace),
    /// The file has no faces.
    NoFaces,
    /// The input is bigger than a limit.
    TooLarge(LimitExceeded),
}

impl std::fmt::Display for ObjParseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidLine { line, message } => {
                write!(formatter, "invalid OBJ data on line {line}: {message}")
            }
            Self::InvalidMesh(error) => write!(formatter, "invalid OBJ mesh: {error}"),
            Self::NoFaces => formatter.write_str("OBJ file contains no faces"),
            Self::TooLarge(exceeded) => write!(formatter, "OBJ file {exceeded}"),
        }
    }
}

impl std::error::Error for ObjParseError {}

impl From<LimitExceeded> for ObjParseError {
    fn from(exceeded: LimitExceeded) -> Self {
        Self::TooLarge(exceeded)
    }
}

/// Reads a Wavefront OBJ file's positions and faces, returning its name and mesh.
pub fn parse_obj(source: &str) -> Result<(String, Mesh), ObjParseError> {
    let mut name = "Imported OBJ".to_owned();
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    let mut corners = 0;
    check(source.len(), limits::MAX_OBJ_BYTES, "bytes")?;

    for (line_index, source_line) in source.lines().enumerate() {
        let line_number = line_index + 1;
        let line = source_line
            .split_once('#')
            .map_or(source_line, |(line, _)| line);
        let mut fields = line.split_whitespace();
        let Some(record) = fields.next() else {
            continue;
        };
        match record {
            "v" => {
                let mut coordinates = fields.take(4);
                let position = [
                    parse_coordinate(coordinates.next(), line_number)?,
                    parse_coordinate(coordinates.next(), line_number)?,
                    parse_coordinate(coordinates.next(), line_number)?,
                ];
                check(vertices.len() + 1, limits::MAX_OBJ_VERTICES, "vertices")?;
                vertices.push(position);
            }
            "f" => {
                let indices = fields
                    .map(|field| parse_face_index(field, vertices.len(), line_number))
                    .collect::<Result<Vec<_>, _>>()?;
                if indices.len() < 3 {
                    return Err(ObjParseError::InvalidLine {
                        line: line_number,
                        message: "a face must reference at least three vertices",
                    });
                }
                corners += indices.len();
                check(corners, limits::MAX_OBJ_CORNERS, "face corners")?;
                faces.push(MeshFace::new(indices, DEFAULT_FACE_COLOR));
            }
            "o" | "g" => {
                let candidate = fields.collect::<Vec<_>>().join(" ");
                check(candidate.len(), limits::MAX_NAME_BYTES, "bytes in one name")?;
                if !candidate.is_empty() {
                    name = candidate;
                }
            }
            _ => {}
        }
    }

    if faces.is_empty() {
        return Err(ObjParseError::NoFaces);
    }
    let mesh = Mesh::new(vertices, faces).map_err(ObjParseError::InvalidMesh)?;
    Ok((name, mesh))
}

fn parse_coordinate(field: Option<&str>, line: usize) -> Result<f32, ObjParseError> {
    let coordinate = field
        .ok_or(ObjParseError::InvalidLine {
            line,
            message: "a vertex must have three coordinates",
        })?
        .parse::<f32>()
        .map_err(|_| ObjParseError::InvalidLine {
            line,
            message: "vertex coordinate is not a number",
        })?;
    if !coordinate.is_finite() || coordinate.abs() > limits::MAX_OBJ_COORDINATE {
        return Err(ObjParseError::InvalidLine {
            line,
            message: "vertex coordinate must be a number of a sensible size",
        });
    }
    Ok(coordinate)
}

fn parse_face_index(field: &str, vertex_count: usize, line: usize) -> Result<usize, ObjParseError> {
    let raw_index = field
        .split('/')
        .next()
        .filter(|value| !value.is_empty())
        .and_then(|value| value.parse::<isize>().ok())
        .filter(|value| *value != 0)
        .ok_or(ObjParseError::InvalidLine {
            line,
            message: "face contains an invalid vertex index",
        })?;
    let resolved = if raw_index > 0 {
        usize::try_from(raw_index - 1).ok()
    } else {
        isize::try_from(vertex_count)
            .ok()
            .and_then(|count| count.checked_add(raw_index))
            .and_then(|index| usize::try_from(index).ok())
    };
    resolved
        .filter(|index| *index < vertex_count)
        .ok_or(ObjParseError::InvalidLine {
            line,
            message: "face references a vertex that has not been defined",
        })
}

#[cfg(test)]
mod tests {
    use super::{ObjParseError, parse_obj};

    #[test]
    fn parses_named_faces_with_positive_negative_and_slash_indices() {
        let (name, mesh) = parse_obj(
            "o Test Cube\n\
             v -1 -1 0\n\
             v 1 -1 0\n\
             v 1 1 0\n\
             v -1 1 0\n\
             vt 0 0\n\
             f 1/1 2/1 3/1 4/1\n\
             f -4 -2 -1\n",
        )
        .expect("valid OBJ should parse");

        assert_eq!(name, "Test Cube");
        assert_eq!(mesh.vertices().len(), 4);
        assert_eq!(mesh.faces()[0].vertices, [0, 1, 2, 3]);
        assert_eq!(mesh.faces()[1].vertices, [0, 2, 3]);
    }

    #[test]
    fn rejects_invalid_indices_non_finite_vertices_and_missing_faces() {
        assert!(matches!(
            parse_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 0"),
            Err(ObjParseError::InvalidLine { line: 4, .. })
        ));
        assert!(matches!(
            parse_obj("v NaN 0 0\n"),
            Err(ObjParseError::InvalidLine { line: 1, .. })
        ));
        assert_eq!(parse_obj("v 0 0 0\n"), Err(ObjParseError::NoFaces));
    }
}
