# Showing the WGPU renderer inside GPUI

The M5 trial from `ROADMAP.md`, run on 4 December 2026 against GPUI at Forge Super revision `63894e4`.
It answers what GPUI allows, what each way costs, and what is recommended (decision D4).

## How GPUI draws, per platform

Read from the GPUI sources at that revision.

| Platform | GPUI's renderer | Way to hand it a GPU texture |
|---|---|---|
| Windows | Its own Direct3D 11 renderer (`gpui_windows`) | None. The `surface` element does not exist there, and `draw_surfaces` is empty. |
| Linux | `wgpu` (`gpui_wgpu`), the released `wgpu` 31, not this renderer's revision | None today: its surface batch does nothing. |
| macOS | Metal (`gpui_apple`) | `surface` takes a `CVPixelBuffer`, but accepts only the two-plane YCbCr video format. The Metal renderer also composites native views. |

So without changing GPUI, a rendered frame can only arrive as an image: render offscreen, read the
pixels back to the CPU, wrap them in a `RenderImage`, and let GPUI upload them again.

## What the image route costs

GTX 680, Windows 11. The first table is `render_scene` offscreen plus readback, medians, with
smoothing on (3,007-node workflow / 5,000-table schema).

| Frame size | Textures and buffers made per frame (the old way) | Kept in a `FrameTarget`, BGRA order |
|---|---|---|
| 1280x800 | 12 / 15 ms | 3.1 / 6.7 ms |
| 1920x1080 | 29 / 33 ms | 5.6 / 7.2 ms |
| 2560x1440 | 45 / 47 ms | 10 / 13 ms |

The GPU's drawing itself takes 0.3 to 7 ms of this; the old cost was mostly creating textures and
buffers, and swapping red and blue on the CPU for GPUI.

The second table is the whole loop inside a GPUI window (`forge-reality-graph-gpui --measure`), a new
view every frame, with GPUI text for names:

| Workload and window | Frame interval, mean / p99 | Render and read back, median |
|---|---|---|
| Workflow, 1280x800 | 16.7 / 18.2 ms | 2.9 ms |
| Workflow, maximized 1920x1009 | 16.7 / 19.8 ms | 4.0 ms |
| Schema, 1280x800 | 16.7 / 19.2 ms | 3.6 ms |
| Schema, maximized 1920x1009 | 16.7 / 18.8 ms | 6.0 ms |

Both hold the display's 60 frames per second. The picture is one frame behind the input.

With the map, search and the other panels added later the same day, maximized runs at first dropped
frames (mean 17.0 to 20.5 ms, p99 33 ms). Leaving out either the map or the names removed it. The map
was being painted as thousands of separate rectangles on every frame; drawn once into an image and
redrawn only when something on it changes, eight runs of both files, windowed and maximized, averaged
16.64 to 16.67 ms with a p99 of 19 to 20 ms, the same as with map and names left out. Describing the
frame to GPUI takes 0.9 to 1.8 ms, mostly placing and building the names. **Anything drawn as many
GPUI elements or quads every frame should be checked this way.**

## A leak found on the way

GPUI keeps every image it has painted in its sprite atlas until `Window::drop_image` is called. The
earlier `forge-reality-wgpu-gpui` demo never called it: its memory grew by about 48 MB a second, from
0.5 GB to 2.1 GB in 40 seconds. With old frames released (`gpu_frames.rs`) it stays at 169 MB. Any
host that streams frames into GPUI must do this.

## The choices

1. **Keep the image route (readback).** Works now on every platform GPUI runs on, with no change to
   GPUI and no `unsafe`. Cost grows with the number of pixels.
2. **Paint through GPUI's own drawing,** as the original viewers do. Sharp and simple, but the CPU does
   the projection and sorting, which is what limited those viewers.
3. **Share the texture, by changing GPUI in Forge Super.** Windows would need a Direct3D 12 or Vulkan
   texture shared with GPUI's Direct3D 11 device; Linux could share the `wgpu` device itself; macOS
   would need a new surface format or a native view. This needs `unsafe` code, different work on each
   platform, and upkeep against GPUI. It was **not** tried, so its effort and gain are unmeasured.
4. **A native child window** with its own `wgpu` surface inside the GPUI window. Not tried. It needs
   platform calls that are `unsafe`, and GPUI panels and menus could not be drawn over it.

## Recommendation for D4

**Accepted 5 December 2026: readback stays.**

**Keep the image route.** It meets 60 frames per second at the sizes measured, and GPUI's text and
panels work over it unchanged, which removes the main weakness of the standalone viewer (its pixel
font). Look again at sharing textures if windows of 2560x1440 or more, several 3D views at once, or
power use make the copy matter.

## Not established

- Only one Windows machine with one old GPU. Linux and macOS were not run.
- 2560x1440 was measured offscreen only, not inside a GPUI window.
- The GPUI window was checked from captures of that window while input was sent to it as window
  messages, not by someone using a mouse.
