# Consuo

Consuo is a desktop cross-stitch pattern designer, DMC color matcher, stitch-progress tracker, and floss stash manager built in Rust with [GPUI](https://www.gpui.rs/).

## Features

- **Pattern Editor:** Multi-layer pixel/stitch canvas with collapsible layer groups, layer opacity, undo/redo, pencil, eraser, flood fill, eyedropper, backstitching, symmetry modes, and a draggable reference image underlay/overlay.
- **DMC Color Matching:** Embedded 617-thread DMC catalog (Stranded Cotton, Variegated, Light Effects, Color Variations, Metallic Pearl, and Étoile) with perceptual CIEDE2000 RGB/HSV color matching and in-place palette color replacement.
- **Stitch Mode & Progress Tracking:** Interactive stitch and backstitch mark-off, active-color spotlighting, parked thread markers, session timer, and completion ETA — saved alongside your pattern in `.consuo.svg`.
- **Stash & Shopping List:** Local SQLite thread inventory (`consuo.db`) with Color Card or DMC code sorting, project skein estimation, and automatic missing-floss shopping lists.
- **Import & Export:**
  - Native `.consuo.svg` (valid SVG + lossless project metadata)
  - Import: layered Photoshop `.psd`, `.png`/raster images (with optional resize, color quantization, dithering, and owned-stash filtering), `.oxs` (Open Cross Stitch), and Pattern Keeper-compatible `.pdf` charts
  - Export: multi-page printable `.pdf` charts (Color & B&W with 10×10 rulers and color key) and `.oxs`

## Building from Source

Requires Rust (edition 2024) and the Windows MSVC toolchain (or platform GPUI prerequisites).

```powershell
cargo build --release -p consuo-app
```

The compiled executable is placed at `target/release/consuo-app.exe`.

### Running Tests

```powershell
cargo test -p consuo-core -p consuo-io
```

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
