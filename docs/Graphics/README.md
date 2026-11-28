# Concept graphics

Everything in this folder is AI-generated concept art. None of it is output
from this engine, and the text inside the images is often garbled. Treat the
files as direction, not as specifications.

## Files

| File | Kind | Feasibility with the current engine |
| --- | --- | --- |
| `Designer (2).png` | Flow Designer 3D, layered L1-L4 stack with a Foreach container | Closest target: translucent boxes, stacked planes, connection lines |
| `Designer (1).png`, `Designer (6).png` | Flow Designer 3D, orbit map with Process Groups and a minimap | Achievable: containers as boxes, orbit/zoom/picking already exist |
| `070ae4ec-...webp` | "Forge Flow" isometric layers with nodes and wires | Achievable as a simplified isometric scene |
| `Designer (3).png`, `Designer (5).png` | Floating-islands world with the same flow | Illustration only: terrain, cities, waterfalls, glow |
| `Designer (4).png` | VR mode with hands and radial menu | Illustration only: needs VR/walk navigation and a 3D UI |
| `Designer (7).png` | "Spatial Workflow Operating System" galaxy | Illustration only |
| `0fb1b16d-...webp`, `70d7c473-...webp`, `9eccb9c7-...webp`, `28de32f1-...webp` | Cyber-city, brain and quantum-field styles | Illustration only |

`Designer (3).png` and `Designer (5).png` show the same scene.

## Gaps between the concepts and the engine

The engine currently provides orbit/zoom cameras, meshes, depth-buffered flat
lighting, click picking and an object inspector. The concepts additionally
assume:

- text rendering inside the 3D scene (labels, node titles, table columns)
- line or curve primitives for connections, with arrowheads
- translucent materials, glow and post-processing
- a node/container/connection data model
- fly-through, walk or VR navigation, a minimap and layer toggles
- execution state overlays and a timeline
