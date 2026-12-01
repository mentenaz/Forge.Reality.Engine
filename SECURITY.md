# Security policy

## Supported versions

Only the latest commit on `main` is supported. The crates are at `0.1.0` and
have not been released; there are no older supported versions.

## Reporting a vulnerability

Please report security problems **privately**, not in a public issue.

1. Open the repository's **Security** tab and choose **Report a vulnerability**
   (GitHub private vulnerability reporting).
2. If that option is not available, open a public issue titled
   `Security contact request` that contains **no details** of the problem. The
   maintainer will reply and arrange a private channel.

Include what you found, how to reproduce it, and which input triggers it
(a file, a flag, a camera sequence). You can expect an acknowledgement, and a
fix or a written assessment, as soon as the maintainer can; this is a
small project with no fixed response time.

## What is in scope

The engine reads files and renders them, so the most likely problems are in
the parsers and the renderer:

- `forge-reality-engine`: the OBJ, workflow (`*.flow.json`, layout) and schema
  (`*.schema.json`) parsers. These currently have **no input size limits**
  (roadmap milestone M4); a very large or deeply nested file can use a lot of
  memory or time. That is a known limitation, not a surprise.
- `forge-reality-renderer-wgpu`: anything that can crash or hang the GPU path.
- `forge-reality-generator`: it writes files only where it is told to.

The workspace forbids `unsafe` code (`[workspace.lints]`), and `cargo deny`
checks dependencies for known advisories on every push.

## Dependencies

Advisories in dependencies are tracked in `deny.toml`. Five "unmaintained"
notices for crates pulled in by GPUI are ignored there, each with a reason
and a date to revisit.
