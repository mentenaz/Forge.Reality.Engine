// SPDX-License-Identifier: GPL-3.0-or-later
//! Saving a scene to JSON and reading it back: its shapes, the objects made
//! of them and how they are nested, the connections and the camera.
//!
//! The file says which version of the format it is in. A file from an older
//! version is upgraded step by step as it is read; one from a newer version is
//! refused rather than half understood.
//!
//! ```json
//! {"format":"forge-reality-scene","version":2,
//!  "meshes":[{"vertices":[[0,0,0],[1,0,0],[0,1,0]],
//!             "faces":[{"vertices":[0,1,2],"color":1074321}]}],
//!  "objects":[{"name":"a","mesh":0,"translation":[0,0,0],
//!              "rotation":[0,0,0],"scale":[1,1,1],
//!              "material":{"opacity":0.5}}]}
//! ```
//!
//! Version 2 added materials.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::limits::{self, LimitExceeded, check};
use crate::{
    Arrow, Camera, Connection, ConnectionPath, InvalidMeshFace, Material, Mesh, MeshFace,
    Projection, SceneError, SceneGraph, Transform,
};

/// The version [`SceneFile::to_json`] writes and the newest one
/// [`SceneFile::parse`] reads.
pub const SCENE_VERSION: u32 = UPGRADES.len() as u32 + 1;

const FORMAT: &str = "forge-reality-scene";

/// Rewrites a file of one version as the next. `UPGRADES[0]` turns version 1
/// into version 2, and so on. A change to the format that older files do not
/// already satisfy adds a step here, which raises [`SCENE_VERSION`].
type Upgrade = fn(&mut Value) -> Result<(), SceneFileError>;
const UPGRADES: &[Upgrade] = &[
    // 1 to 2: an object may have a material. One without has the default,
    // which is how version 1 objects looked, so nothing needs rewriting.
    |_| Ok(()),
];

/// A scene as it is saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneFile {
    /// The shapes, each stored once however many objects use it.
    pub meshes: Vec<Mesh>,
    /// The objects. A parent comes before its children.
    pub objects: Vec<SceneObject>,
    /// The lines and arrows.
    pub connections: Vec<Connection>,
    /// Where the scene was being looked at from, if that was saved.
    pub camera: Option<Camera>,
}

/// One object of a saved scene.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneObject {
    /// The object's name; it need not be unique.
    pub name: String,
    /// Index into [`SceneFile::meshes`]; `None` for an object with no shape,
    /// such as one that only groups others.
    pub mesh: Option<usize>,
    /// Where it is, relative to its parent.
    pub transform: Transform,
    /// What its surface is like.
    pub material: Material,
    /// Index into [`SceneFile::objects`] of the object that holds this one.
    pub parent: Option<usize>,
}

/// Why a scene could not be read or written.
#[derive(Debug)]
pub enum SceneFileError {
    /// The text is not JSON of the expected shape.
    Json(serde_json::Error),
    /// The text is JSON, but not a saved scene.
    NotAScene,
    /// A version this code cannot read.
    Version(u64),
    /// More text, objects, vertices or connections than the limits allow.
    TooLarge(LimitExceeded),
    /// A face of a mesh cannot be used.
    Mesh {
        /// Which mesh, counting from 0.
        mesh: usize,
        /// What is wrong with it.
        error: InvalidMeshFace,
    },
    /// An object or connection refers to something that is not there, or
    /// holds a number that is not usable.
    Invalid(String),
}

impl std::fmt::Display for SceneFileError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(error) => write!(formatter, "not a readable scene: {error}"),
            Self::NotAScene => formatter.write_str("not a saved scene"),
            Self::Version(version) => write!(
                formatter,
                "scene version {version} cannot be read; this program reads up to {SCENE_VERSION}"
            ),
            Self::TooLarge(error) => error.fmt(formatter),
            Self::Mesh { mesh, error } => write!(formatter, "mesh {mesh}: {error}"),
            Self::Invalid(what) => formatter.write_str(what),
        }
    }
}

impl std::error::Error for SceneFileError {}

impl From<LimitExceeded> for SceneFileError {
    fn from(error: LimitExceeded) -> Self {
        Self::TooLarge(error)
    }
}

impl SceneFile {
    /// Reads a saved scene, upgrading an older version. Refuses newer
    /// versions, oversized input, references to things that are not there and
    /// numbers that are not finite or are absurdly large.
    pub fn parse(text: &str) -> Result<Self, SceneFileError> {
        check(text.len(), limits::MAX_JSON_BYTES, "bytes of scene")?;
        let mut value: Value = serde_json::from_str(text).map_err(SceneFileError::Json)?;
        upgrade(&mut value, UPGRADES)?;
        let document: Document = serde_json::from_value(value).map_err(SceneFileError::Json)?;
        document.check_sizes()?;
        let meshes = document
            .meshes
            .into_iter()
            .enumerate()
            .map(|(index, mesh)| {
                let faces = mesh
                    .faces
                    .into_iter()
                    .map(|face| MeshFace::new(face.vertices, face.color))
                    .collect();
                Mesh::new(mesh.vertices, faces)
                    .map_err(|error| SceneFileError::Mesh { mesh: index, error })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let scene = Self {
            meshes,
            objects: document
                .objects
                .into_iter()
                .map(SceneObject::from)
                .collect(),
            connections: document
                .connections
                .into_iter()
                .map(Connection::from)
                .collect(),
            camera: document.camera.map(Camera::from),
        };
        scene.validate()?;
        Ok(scene)
    }

    /// The scene as JSON in the current version. Refuses anything
    /// [`SceneFile::parse`] would not read back.
    pub fn to_json(&self) -> Result<String, SceneFileError> {
        self.validate()?;
        let document = Document::from(self);
        document.check_sizes()?;
        let text = serde_json::to_string(&document).map_err(SceneFileError::Json)?;
        check(text.len(), limits::MAX_JSON_BYTES, "bytes of scene")?;
        Ok(text)
    }

    /// The objects as a scene graph, nested as saved, with each node's data
    /// its index in [`SceneFile::objects`] and its bounds its mesh's.
    pub fn graph(&self) -> Result<SceneGraph<usize>, SceneError> {
        let mut graph = SceneGraph::new();
        let mut ids = Vec::with_capacity(self.objects.len());
        for (index, object) in self.objects.iter().enumerate() {
            let id = match object.parent {
                Some(parent) => {
                    let parent = *ids.get(parent).ok_or(SceneError::NoSuchParent)?;
                    graph.add_child(parent, index, object.transform)?
                }
                None => graph.add(index, object.transform)?,
            };
            let mesh = object.mesh.and_then(|mesh| self.meshes.get(mesh));
            graph.set_bounds(id, mesh.and_then(Mesh::bounds));
            ids.push(id);
        }
        graph.update();
        Ok(graph)
    }

    fn validate(&self) -> Result<(), SceneFileError> {
        let invalid = |what: String| Err(SceneFileError::Invalid(what));
        for (index, mesh) in self.meshes.iter().enumerate() {
            if !mesh.vertices().iter().all(|&vertex| usable(vertex)) {
                return invalid(format!("mesh {index} has a vertex that is not usable"));
            }
            if mesh.faces().iter().any(|face| face.color > 0xff_ffff) {
                return invalid(format!("mesh {index} has a color that is not 0xRRGGBB"));
            }
        }
        for (index, object) in self.objects.iter().enumerate() {
            if object.mesh.is_some_and(|mesh| mesh >= self.meshes.len()) {
                return invalid(format!("object {index} uses a mesh that is not there"));
            }
            // Parents first, so that no chain of parents can go in a circle.
            if object.parent.is_some_and(|parent| parent >= index) {
                return invalid(format!("object {index} must come after its parent"));
            }
            let Transform {
                translation,
                rotation,
                scale,
            } = object.transform;
            if ![translation, rotation, scale].into_iter().all(usable) {
                return invalid(format!("object {index} is placed by unusable numbers"));
            }
            if !object.material.is_valid() {
                return invalid(format!("object {index} has a material that is not usable"));
            }
        }
        for (index, connection) in self.connections.iter().enumerate() {
            let points = match connection.path {
                ConnectionPath::Line { from, to } => [from, from, to, to],
                ConnectionPath::Cubic {
                    from,
                    control1,
                    control2,
                    to,
                } => [from, control1, control2, to],
            };
            let arrow = connection
                .arrow
                .map_or([0.0; 3], |arrow| [arrow.length, arrow.width, 0.0]);
            if !points.iter().all(|point| usable(point.to_array()))
                || !usable(arrow)
                || arrow.iter().any(|&size| size < 0.0)
                || connection.color > 0xff_ffff
            {
                return invalid(format!("connection {index} is not usable"));
            }
        }
        if let Some(camera) = self.camera {
            let Projection {
                distance,
                near,
                far,
                ..
            } = camera.projection;
            let angles = [camera.yaw, camera.pitch, camera.roll];
            let lengths = [distance, near, far];
            if !usable(angles)
                || !usable(camera.target)
                || !usable(lengths)
                || !usable([camera.zoom, 0.0, 0.0])
                || camera.zoom <= 0.0
                || distance <= 0.0
                || near <= 0.0
                || far <= near
            {
                return invalid("the camera is not usable".to_owned());
            }
        }
        Ok(())
    }
}

/// Finite and no farther from zero than the OBJ importer allows.
fn usable(values: [f32; 3]) -> bool {
    values
        .iter()
        .all(|value| value.abs() <= limits::MAX_OBJ_COORDINATE)
}

/// Brings a parsed file up to the version after the last of `upgrades`.
fn upgrade(value: &mut Value, upgrades: &[Upgrade]) -> Result<(), SceneFileError> {
    if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(SceneFileError::NotAScene);
    }
    let version = value
        .get("version")
        .and_then(Value::as_u64)
        .ok_or(SceneFileError::NotAScene)?;
    let newest = upgrades.len() as u64 + 1;
    if version == 0 || version > newest {
        return Err(SceneFileError::Version(version));
    }
    for step in &upgrades[version as usize - 1..] {
        step(value)?;
    }
    if let Some(object) = value.as_object_mut() {
        object.insert("version".to_owned(), newest.into());
    }
    Ok(())
}

// The file's own shapes, kept apart from the engine's types so that changing
// a type cannot silently change the format.

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    version: u32,
    #[serde(default)]
    meshes: Vec<MeshEntry>,
    #[serde(default)]
    objects: Vec<ObjectEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    connections: Vec<ConnectionEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    camera: Option<CameraEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MeshEntry {
    vertices: Vec<[f32; 3]>,
    faces: Vec<FaceEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FaceEntry {
    vertices: Vec<usize>,
    color: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ObjectEntry {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mesh: Option<usize>,
    translation: [f32; 3],
    rotation: [f32; 3],
    scale: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    material: Option<MaterialEntry>,
}

/// A value left out is the default material's.
#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct MaterialEntry {
    opacity: f32,
    shine: f32,
    sharpness: f32,
    metallic: f32,
    glow: f32,
}

impl Default for MaterialEntry {
    fn default() -> Self {
        Self::from(Material::DEFAULT)
    }
}

impl From<Material> for MaterialEntry {
    fn from(material: Material) -> Self {
        Self {
            opacity: material.opacity,
            shine: material.shine,
            sharpness: material.sharpness,
            metallic: material.metallic,
            glow: material.glow,
        }
    }
}

impl From<MaterialEntry> for Material {
    fn from(entry: MaterialEntry) -> Self {
        Self {
            opacity: entry.opacity,
            shine: entry.shine,
            sharpness: entry.sharpness,
            metallic: entry.metallic,
            glow: entry.glow,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConnectionEntry {
    from: [f32; 3],
    to: [f32; 3],
    /// The two control points of a curve; absent for a straight line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    controls: Option<[[f32; 3]; 2]>,
    color: u32,
    /// The arrowhead's length and width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    arrow: Option<[f32; 2]>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraEntry {
    yaw: f32,
    pitch: f32,
    roll: f32,
    zoom: f32,
    target: [f32; 3],
    distance: f32,
    near: f32,
    far: f32,
    dolly_out: bool,
}

impl Document {
    fn check_sizes(&self) -> Result<(), LimitExceeded> {
        check(self.meshes.len(), limits::MAX_NODES, "meshes")?;
        check(self.objects.len(), limits::MAX_NODES, "objects")?;
        check(self.connections.len(), limits::MAX_EDGES, "connections")?;
        let vertices = self.meshes.iter().map(|mesh| mesh.vertices.len()).sum();
        check(vertices, limits::MAX_OBJ_VERTICES, "vertices")?;
        let corners = self
            .meshes
            .iter()
            .flat_map(|mesh| &mesh.faces)
            .map(|face| face.vertices.len())
            .sum();
        check(corners, limits::MAX_OBJ_CORNERS, "face corners")
    }
}

impl From<&SceneFile> for Document {
    fn from(scene: &SceneFile) -> Self {
        Self {
            format: FORMAT.to_owned(),
            version: SCENE_VERSION,
            meshes: scene
                .meshes
                .iter()
                .map(|mesh| MeshEntry {
                    vertices: mesh.vertices().to_vec(),
                    faces: mesh
                        .faces()
                        .iter()
                        .map(|face| FaceEntry {
                            vertices: face.vertices.clone(),
                            color: face.color,
                        })
                        .collect(),
                })
                .collect(),
            objects: scene
                .objects
                .iter()
                .map(|object| ObjectEntry {
                    name: object.name.clone(),
                    mesh: object.mesh,
                    translation: object.transform.translation,
                    rotation: object.transform.rotation,
                    scale: object.transform.scale,
                    parent: object.parent,
                    material: (object.material != Material::DEFAULT)
                        .then(|| object.material.into()),
                })
                .collect(),
            connections: scene
                .connections
                .iter()
                .map(|connection| {
                    let (from, to, controls) = match connection.path {
                        ConnectionPath::Line { from, to } => (from, to, None),
                        ConnectionPath::Cubic {
                            from,
                            control1,
                            control2,
                            to,
                        } => (from, to, Some([control1.to_array(), control2.to_array()])),
                    };
                    ConnectionEntry {
                        from: from.to_array(),
                        to: to.to_array(),
                        controls,
                        color: connection.color,
                        arrow: connection.arrow.map(|arrow| [arrow.length, arrow.width]),
                    }
                })
                .collect(),
            camera: scene.camera.map(|camera| CameraEntry {
                yaw: camera.yaw,
                pitch: camera.pitch,
                roll: camera.roll,
                zoom: camera.zoom,
                target: camera.target,
                distance: camera.projection.distance,
                near: camera.projection.near,
                far: camera.projection.far,
                dolly_out: camera.projection.dolly_out,
            }),
        }
    }
}

impl From<ObjectEntry> for SceneObject {
    fn from(entry: ObjectEntry) -> Self {
        Self {
            name: entry.name,
            mesh: entry.mesh,
            transform: Transform::new(entry.translation, entry.rotation, entry.scale),
            parent: entry.parent,
            material: entry.material.map(Material::from).unwrap_or_default(),
        }
    }
}

impl From<ConnectionEntry> for Connection {
    fn from(entry: ConnectionEntry) -> Self {
        let (from, to) = (Vec3::from(entry.from), Vec3::from(entry.to));
        let path = match entry.controls {
            None => ConnectionPath::Line { from, to },
            Some([control1, control2]) => ConnectionPath::Cubic {
                from,
                control1: control1.into(),
                control2: control2.into(),
                to,
            },
        };
        let connection = Connection::new(path, entry.color);
        match entry.arrow {
            Some([length, width]) => connection.with_arrow(Arrow { length, width }),
            None => connection,
        }
    }
}

impl From<CameraEntry> for Camera {
    fn from(entry: CameraEntry) -> Self {
        Self {
            yaw: entry.yaw,
            pitch: entry.pitch,
            roll: entry.roll,
            zoom: entry.zoom,
            target: entry.target,
            projection: Projection {
                distance: entry.distance,
                near: entry.near,
                far: entry.far,
                dolly_out: entry.dolly_out,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two cubes and a pyramid, one cube inside an empty group, a line and an
    /// arrow, seen from the isometric angle.
    fn sample() -> SceneFile {
        let object = |name: &str, mesh, parent| SceneObject {
            name: name.to_owned(),
            mesh,
            transform: Transform::new([1.5, -0.25, 3.0], [0.1, 0.2, 0.3], [2.0, 1.0, -0.5]),
            parent,
            material: Material::DEFAULT,
        };
        let glass = SceneObject {
            material: Material::GLASS,
            ..object("point", Some(1), None)
        };
        SceneFile {
            meshes: vec![Mesh::cube(), Mesh::pyramid()],
            objects: vec![
                object("group", None, None),
                object("inside", Some(0), Some(0)),
                object("alone", Some(0), None),
                glass,
            ],
            connections: vec![
                Connection::new(
                    ConnectionPath::Line {
                        from: Vec3::ZERO,
                        to: Vec3::X,
                    },
                    0x123456,
                ),
                Connection::new(ConnectionPath::arched(Vec3::ZERO, Vec3::Z, 0.5), 0xffffff)
                    .with_arrow(Arrow {
                        length: 0.1,
                        width: 0.05,
                    }),
            ],
            camera: Some(Camera {
                target: [0.5, 0.0, -2.0],
                ..Camera::isometric()
            }),
        }
    }

    #[test]
    fn a_scene_reads_back_as_it_was_written() {
        let scene = sample();
        let text = scene.to_json().expect("writes");
        assert_eq!(SceneFile::parse(&text).expect("reads"), scene);
        let empty = SceneFile::default();
        let text = empty.to_json().expect("writes");
        assert_eq!(SceneFile::parse(&text).expect("reads"), empty);
    }

    /// A version 1 file as written when the format was made. It must go on
    /// being read, whatever later versions change.
    #[test]
    fn a_version_1_file_still_reads() {
        let text = r#"{"format":"forge-reality-scene","version":1,
            "meshes":[{"vertices":[[0,0,0],[1,0,0],[0,1,0]],
                       "faces":[{"vertices":[0,1,2],"color":1074321}]}],
            "objects":[{"name":"a","mesh":0,"translation":[1,2,3],
                        "rotation":[0,0,0],"scale":[1,1,1]},
                       {"name":"b","translation":[0,0,0],
                        "rotation":[0,0,0],"scale":[1,1,1],"parent":0}],
            "connections":[{"from":[0,0,0],"to":[1,0,0],"color":255,"arrow":[0.1,0.05]}],
            "camera":{"yaw":0.5,"pitch":0.5,"roll":0,"zoom":1,"target":[0,0,0],
                      "distance":4.5,"near":0.1,"far":100,"dolly_out":false}}"#;
        let scene = SceneFile::parse(text).expect("reads");
        assert_eq!(scene.objects.len(), 2);
        assert_eq!(scene.objects[1].parent, Some(0));
        assert_eq!(scene.meshes[0].faces()[0].color, 1074321);
        assert_eq!(scene.objects[0].material, Material::DEFAULT);
        assert_eq!(scene.connections.len(), 1);
        assert!(scene.camera.is_some());
    }

    /// The same for version 2, which has materials.
    #[test]
    fn a_version_2_file_still_reads() {
        let text = r#"{"format":"forge-reality-scene","version":2,
            "objects":[{"name":"a","translation":[0,0,0],"rotation":[0,0,0],"scale":[1,1,1],
                        "material":{"opacity":0.5,"metallic":1}}]}"#;
        let scene = SceneFile::parse(text).expect("reads");
        let expected = Material {
            opacity: 0.5,
            metallic: 1.0,
            ..Material::DEFAULT
        };
        assert_eq!(scene.objects[0].material, expected);
    }

    #[test]
    fn the_graph_nests_objects_as_saved() {
        let scene = sample();
        let graph = scene.graph().expect("builds");
        assert_eq!(graph.len(), 4);
        let inside = graph
            .iter()
            .find(|&(_, &index)| index == 1)
            .map(|(id, _)| id)
            .expect("there");
        let parent = graph.parent(inside).expect("has a parent");
        assert_eq!(graph.get(parent), Some(&0));
    }

    #[test]
    fn older_files_are_upgraded_one_version_at_a_time() {
        fn mark(value: &mut Value, mark: &str) -> Result<(), SceneFileError> {
            let seen = value["seen"].as_str().unwrap_or_default().to_owned();
            value["seen"] = Value::from(seen + mark);
            Ok(())
        }
        let upgrades: &[Upgrade] = &[|v| mark(v, "a"), |v| mark(v, "b")];
        for (version, seen) in [(1, "ab"), (2, "b"), (3, "")] {
            let mut value = serde_json::json!({ "format": FORMAT, "version": version });
            upgrade(&mut value, upgrades).expect("upgrades");
            assert_eq!(value["seen"].as_str().unwrap_or_default(), seen);
            assert_eq!(value["version"], 3);
        }
    }

    #[test]
    fn other_files_and_newer_versions_are_refused() {
        for text in ["{}", "[]", r#"{"format":"other","version":1}"#] {
            assert!(matches!(
                SceneFile::parse(text),
                Err(SceneFileError::NotAScene)
            ));
        }
        for version in [0, u64::from(SCENE_VERSION) + 1] {
            let text = format!(r#"{{"format":"{FORMAT}","version":{version}}}"#);
            assert!(matches!(
                SceneFile::parse(&text),
                Err(SceneFileError::Version(found)) if found == version
            ));
        }
        assert!(matches!(
            SceneFile::parse("not json"),
            Err(SceneFileError::Json(_))
        ));
    }

    #[test]
    fn broken_scenes_are_neither_read_nor_written() {
        let broken: [fn(&mut SceneFile); 8] = [
            |scene| scene.objects[0].material.opacity = 2.0,
            |scene| scene.objects[1].mesh = Some(9),
            |scene| scene.objects[0].parent = Some(1),
            |scene| scene.objects[1].parent = Some(1),
            |scene| scene.objects[0].transform.translation[0] = f32::NAN,
            |scene| scene.connections[0].color = 0x1_00_00_00,
            |scene| scene.camera.as_mut().expect("camera").zoom = 0.0,
            |scene| scene.camera.as_mut().expect("camera").projection.far = 0.0,
        ];
        for (case, spoil) in broken.into_iter().enumerate() {
            let mut scene = sample();
            spoil(&mut scene);
            assert!(
                matches!(scene.to_json(), Err(SceneFileError::Invalid(_))),
                "case {case}"
            );
        }
        let text = sample().to_json().expect("writes");
        for (from, to) in [
            (r#""vertices":[0,3,2,1]"#, r#""vertices":[0,3,99,1]"#),
            (r#""name":"alone""#, r#""name":"alone","extra":1"#),
        ] {
            assert!(text.contains(from), "{from}");
            assert!(SceneFile::parse(&text.replacen(from, to, 1)).is_err());
        }
    }
}
