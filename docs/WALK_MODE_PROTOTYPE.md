# Walk mode: a prototype to test the idea

Written 5 December 2026. A plan, not yet built.

## 1. The idea

Go into your data and move around in it: a Google Earth street view for a database. A VR version
is the longer dream.

This prototype tests the exciting part, **being inside a database**, before any work on VR or on
putting a 3D view into Forge Super (`FORGE_SUPER_INTEGRATION.md`). It stays in this repository.
Forge Super is not changed, its builds are not affected, and it takes no new dependency.

**The question it answers:** does walking through a schema help you understand it, and would you
come back to it once it is no longer new?

## 2. Why schemas

A database is like a place. It has lasting structure that you return to and can learn your way
around. A workflow is a sequence, which reads better flat, so workflows are not part of this.

| In the database | In the world |
|---|---|
| A schema, or a connected group of tables | A district |
| A table | A building |
| Number of columns | Its floor area or height |
| Number of rows | Its height (when known) |
| A foreign key | A road or bridge |
| A table much else depends on | A landmark seen from far away |
| A table with no relations | A house with no road to it |

## 3. What exists already

Read from the code at the time of writing.

| Needed | State |
|---|---|
| Schema loading, validation, boxes and links | `schema.rs` |
| Search by table name | `Schema::search` |
| Flying smoothly to a place | `CameraFlight` in `flight.rs` |
| A small overview map | `minimap.rs` |
| A viewer with labels, search, menu and inspector | `forge-reality-graph-gpui` in `examples/gpui_demo` |
| A layout that is the same every time for the same schema | `layout_nodes` in `schema.rs` |
| **Walking** | Not built |
| **A world big enough to walk in** | No: `layout_nodes` shrinks the whole layout, boxes included, to fit a radius of 2.2 |
| **A layout that stays put when the schema changes** | Unknown: the same input gives the same layout, but one added table may move many |
| **Row counts** | Not in the schema format |
| **A table that references itself** | Not drawn |
| **VR** | Not built, and not part of this prototype |

## 4. What to build

### Stage 0: real data (0.5 to 1 day)

- Export one real database to the schema JSON format. A script reading `information_schema` is
  enough.
- Use a database of your own with at least 40 tables. If none is big enough, add a generated one
  (`forge-reality-generator -- schema --tables 200`), but judge the idea on the real one: you
  cannot tell whether you learned something from random data.
- **Never commit an export of a client's or employer's database.** This repository is public. Keep
  exports outside it.

### Stage 1: a world to stand in (1 to 2 days)

- A layout option that keeps boxes at a fixed size and lets the world grow, instead of fitting it
  to a radius. The current behaviour stays the default.
- Check what one added table does to the layout. If many buildings move, keep the previous
  positions (a layout file beside the schema) and place only the new ones.
- An optional `row_count` per table, used for building height. Use a logarithmic scale, or one big
  table will dwarf everything.

### Stage 2: walking (1 to 2 days)

In the engine crate, with tests, free of any UI framework:

- A walker: a position on the ground, a heading and a head tilt, advanced by input and elapsed
  time.
- Buildings that cannot be walked through.
- A conversion to the existing `Camera`. This looks possible without renderer changes: put the
  target one lens distance ahead of the eye, and lower the zoom to widen the view to about 60 to
  70 degrees (it is about 36 degrees at zoom 1). Confirm this first.

### Stage 3: in the viewer (3 to 5 days)

In `forge-reality-graph-gpui`:

| Control | Does |
|---|---|
| `Tab` | Switch between walking and the map view from above |
| `W` `A` `S` `D` | Walk |
| Hold right mouse and move | Look around |
| `Shift` | Walk faster |
| Search, then `Enter` | **Take me there**: fly to that table and face it |
| Click a building | Its columns and relations, in the inspector |
| `Backspace` | Go back to where you were |

- **Signs:** each building shows its name, readable from a street away and fading with distance,
  so the view does not fill with text.
- **Roads:** a selected table lights up its relations and the buildings at the other end, with a
  clear difference between "depends on" and "depended on by".
- **A minimap** that shows where you are and which way you face.

### Total

About **6 to 10 focused days**. These are guesses. Stop at 10 days and judge what exists.

## 5. How to judge it

Decide this **before** building, so that effort already spent does not decide it.

Try each task twice on your real database: once in walk mode, once in Forge Super's current 2D
schema graph. Write down the time and whether you got the right answer.

| # | Task | What it tests |
|---|---|---|
| 1 | Find a table you know by name | Getting around |
| 2 | List what depends on a given table | Reading relations |
| 3 | Say how two tables far apart are connected | Following paths |
| 4 | Point out the most central tables and the forgotten ones | Seeing the shape |
| 5 | A week later, find three tables again **without search** | Learning the place |

Better still, have one other developer try tasks 2 to 4 on a database they do not know.

### Keep going if

- walk mode, with its map and "take me there", is **no worse than twice as slow** on tasks 1 and 2;
- it is **clearly better on at least two of tasks 3, 4 and 5**;
- you learned at least one thing about the database you did not know;
- a week later you **want** to open it, without having to talk yourself into it.

### Drop it, or keep it only as a showpiece, if

- you spend most of the time in the map view, which would mean the street level adds little;
- you keep getting lost;
- it is impressive for ten minutes and then you go back to 2D.

A showpiece is a respectable result. It would then be judged as one: something to show people, with
its cost weighed against that, not as a daily tool.

## 6. If it passes

In this order, each deciding whether the next happens:

1. **A headset experiment**, still a separate program here. It needs OpenXR, two views at a high
   and steady frame rate, comfortable movement (teleporting rather than gliding), and text readable
   in a headset. Not estimated.
2. **A place in Forge Super.** `FORGE_SUPER_INTEGRATION.md` covers it. VR would not run through
   Forge's window: frames there are copied back from the graphics card, which is too slow for a
   headset. Walk mode in a tab is possible; VR stays a program of its own.

## 7. Not in this prototype

VR and hands, editing the database, live row data or queries inside the world, workflows, scenery
and visual effects, and any change to Forge Super.

Live data is the obvious next wish ("live in your data"). Leave it until walking has proven itself:
it needs a database connection, care with real data on screen, and an answer to what a row looks
like in a building.

## 8. Risks

| Risk | What to do about it |
|---|---|
| Street level hides the big picture | The map view is one key away |
| Walking is slower than searching | "Take me there" |
| Big schemas become a maze | Districts with names; roads lit only for what is selected |
| Names unreadable or overlapping | Fade with distance; show the nearest few |
| The layout changes and what you learned is lost | Check in stage 1 |
| The prototype grows into a product by itself | The 10 day limit, and the criteria in section 5 |
| Motion sickness, later in VR | Teleporting, a steady frame rate, short sessions |

## 9. Working notes

- Camera and movement maths belong in the engine crate; input and drawing in the demo
  (`AGENTS.md`).
- Run the validation commands in `AGENTS.md` with `-j 8`.
- Keep the work on its own branch, so that dropping it costs nothing.
