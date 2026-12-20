use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use consuo_core::{Project, StitchCell, rgb_to_hex};

const METADATA_START: &str = "<metadata id=\"consuo-data\"><![CDATA[";
const METADATA_END: &str = "]]></metadata>";

/// Renders a `Project` into a valid, self-contained hybrid `.consuo.svg` string.
///
/// - Visual SVG elements (`<rect>`, `<g>`, `<line>`, `<image>`) allow instant previewing
///   in browsers, Windows Explorer, and Inkscape.
/// - `<metadata id="consuo-data">` preserves the 100% lossless Consuo project state
///   (DMC lines, symbols, fabric spec, layer locks, progress bitset, reference image).
pub fn serialize_project_svg(project: &Project) -> Result<String> {
    let mut svg = String::with_capacity(16 * 1024);
    let view_w = project.width;
    let view_h = project.height;
    let display_w = view_w * 10;
    let display_h = view_h * 10;

    writeln!(
        svg,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>"
    )?;
    writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {view_w} {view_h}\" width=\"{display_w}\" height=\"{display_h}\" shape-rendering=\"crispEdges\">"
    )?;
    writeln!(svg, "  <title>{}</title>", escape_xml(&project.title))?;

    // Fabric background
    writeln!(
        svg,
        "  <rect id=\"fabric\" x=\"0\" y=\"0\" width=\"{view_w}\" height=\"{view_h}\" fill=\"{}\"/>",
        rgb_to_hex(project.fabric.color_rgb)
    )?;

    // Reference image underlay (when behind stitches)
    if let Some(ref_img) = &project.reference_image {
        if ref_img.visible && !ref_img.above_stitches {
            write_reference_image_svg(&mut svg, ref_img, view_w, view_h)?;
        }
    }

    // Stitch layers (bottom to top)
    for (layer_idx, layer) in project.layers.iter().enumerate() {
        let display_attr = if layer.visible { "" } else { " display=\"none\"" };
        writeln!(
            svg,
            "  <g id=\"layer-{layer_idx}\" data-name=\"{}\" opacity=\"{:.3}\"{display_attr}>",
            escape_xml(&layer.name),
            layer.opacity.clamp(0.0, 1.0)
        )?;

        // Run-length merged horizontal <rect> elements for compact, fast SVG output
        for y in 0..project.height {
            let mut x = 0;
            while x < project.width {
                let cell = layer.cells[(y * project.width + x) as usize];
                if let StitchCell::Full(pal_idx) = cell {
                    let start_x = x;
                    while x < project.width
                        && layer.cells[(y * project.width + x) as usize] == StitchCell::Full(pal_idx)
                    {
                        x += 1;
                    }
                    let run_w = x - start_x;
                    if let Some(entry) = project.palette.get(pal_idx as usize) {
                        writeln!(
                            svg,
                            "    <rect x=\"{start_x}\" y=\"{y}\" width=\"{run_w}\" height=\"1\" fill=\"{}\"/>",
                            rgb_to_hex(entry.rgb)
                        )?;
                    }
                } else {
                    x += 1;
                }
            }
        }

        // Vector backstitches
        for bs in &layer.backstitches {
            if let Some(entry) = project.palette.get(bs.palette_index as usize) {
                let x1 = bs.start.x as f32 * 0.5;
                let y1 = bs.start.y as f32 * 0.5;
                let x2 = bs.end.x as f32 * 0.5;
                let y2 = bs.end.y as f32 * 0.5;
                let sw = 0.12 * (bs.strands.max(1) as f32 * 0.7);
                writeln!(
                    svg,
                    "    <line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"{}\" stroke-width=\"{sw:.3}\" stroke-linecap=\"round\"/>",
                    rgb_to_hex(entry.rgb)
                )?;
            }
        }

        writeln!(svg, "  </g>")?;
    }

    // Reference image overlay (when above stitches)
    if let Some(ref_img) = &project.reference_image {
        if ref_img.visible && ref_img.above_stitches {
            write_reference_image_svg(&mut svg, ref_img, view_w, view_h)?;
        }
    }

    // Lossless embedded Consuo project JSON
    let json = serde_json::to_string(project).context("failed to serialize project metadata")?;
    let safe_json = json.replace("]]>", "]]]]><![CDATA[>");
    writeln!(svg, "  {METADATA_START}{safe_json}{METADATA_END}")?;
    writeln!(svg, "</svg>")?;

    Ok(svg)
}

fn write_reference_image_svg(
    svg: &mut String,
    ref_img: &consuo_core::ReferenceImage,
    view_w: u32,
    view_h: u32,
) -> Result<()> {
    let w = view_w as f32 * ref_img.scale.max(0.05);
    let h = view_h as f32 * ref_img.scale.max(0.05);
    writeln!(
        svg,
        "  <image id=\"reference-image\" x=\"{:.2}\" y=\"{:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" opacity=\"{:.3}\" preserveAspectRatio=\"xMidYMid meet\" href=\"data:image/png;base64,{}\"/>",
        ref_img.offset_x,
        ref_img.offset_y,
        ref_img.opacity.clamp(0.0, 1.0),
        ref_img.png_base64
    )?;
    Ok(())
}

pub fn deserialize_project_svg(svg: &str) -> Result<Project> {
    let start = svg
        .find(METADATA_START)
        .context("SVG does not contain embedded Consuo project metadata")?;
    let rest = &svg[start + METADATA_START.len()..];
    let end = rest
        .find(METADATA_END)
        .context("unterminated Consuo metadata block in SVG")?;
    let raw_json = rest[..end].replace("]]]]><![CDATA[>", "]]>");
    let project: Project =
        serde_json::from_str(&raw_json).context("invalid Consuo JSON inside SVG metadata")?;
    Ok(project)
}

/// Saves a project atomically as a hybrid `.consuo.svg` file (write to sibling temp file, then rename).
pub fn save_project(project: &Project, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create directory {}", parent.display()))?;
        }
    }
    let svg = serialize_project_svg(project)?;
    let tmp_path = path.with_extension("consuo.tmp");
    fs::write(&tmp_path, svg.as_bytes())
        .with_context(|| format!("failed to write temporary file {}", tmp_path.display()))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)
        .with_context(|| format!("failed to move {} to {}", tmp_path.display(), path.display()))?;
    Ok(())
}

/// Loads either a hybrid `.consuo.svg` file or a legacy raw `.consuo` JSON file.
pub fn load_project(path: &Path) -> Result<Project> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read project {}", path.display()))?;
    let trimmed = text.trim_start();
    if trimmed.starts_with('<') {
        deserialize_project_svg(trimmed)
    } else if trimmed.starts_with('{') {
        let project: Project = serde_json::from_str(trimmed)
            .with_context(|| format!("invalid JSON project {}", path.display()))?;
        Ok(project)
    } else {
        bail!("unrecognized project file format in {}", path.display());
    }
}

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
