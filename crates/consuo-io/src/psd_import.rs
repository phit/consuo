use std::collections::HashMap;
use std::fs;
use std::path::Path;

use ag_psd::psd::{Layer, ReadOptions};
use ag_psd::{PixelData, read_psd};
use anyhow::{Context, Result, anyhow};
use consuo_core::{
    ColorMatcher, MatchFilter, PaletteIndex, PatternLayer, Project, Stash, StitchCell,
    ThreadCatalog,
};

#[derive(Debug, Clone)]
pub struct PsdImportOptions {
    pub title: String,
    pub alpha_threshold: u8,
    pub cotton_only: bool,
    pub owned_only: bool,
}

impl Default for PsdImportOptions {
    fn default() -> Self {
        Self {
            title: "Imported PSD".to_string(),
            alpha_threshold: 128,
            cotton_only: true,
            owned_only: false,
        }
    }
}

pub fn import_psd_file(
    path: &Path,
    options: &PsdImportOptions,
    stash: Option<&Stash>,
) -> Result<Project> {
    let bytes =
        fs::read(path).with_context(|| format!("failed to read PSD file {}", path.display()))?;
    import_psd_bytes(&bytes, options, stash)
}

pub fn import_psd_bytes(
    bytes: &[u8],
    options: &PsdImportOptions,
    stash: Option<&Stash>,
) -> Result<Project> {
    let psd = read_psd(bytes, &ReadOptions::default())
        .map_err(|e| anyhow!("failed to parse PSD: {e:?}"))?;

    let doc_w = (psd.width.round().max(1.0) as u32).min(500);
    let doc_h = (psd.height.round().max(1.0) as u32).min(500);
    let mut project = Project::new(options.title.clone(), doc_w, doc_h);
    project.layers.clear();

    let catalog = ThreadCatalog::global();
    let matcher = ColorMatcher::new(catalog);
    let mut rgb_cache: HashMap<[u8; 3], PaletteIndex> = HashMap::new();

    if let Some(children) = &psd.children {
        let mut flat_layers = Vec::new();
        collect_leaf_layers(children, None, true, 1.0, &mut flat_layers);

        for (group, name, visible, opacity, left, top, pixels) in flat_layers {
            let mut layer = PatternLayer::new(name, doc_w, doc_h);
            layer.group = group;
            layer.visible = visible;
            layer.opacity = opacity;
            map_pixel_data_to_layer(
                pixels,
                left,
                top,
                doc_w,
                doc_h,
                &mut layer,
                &mut project,
                &matcher,
                &mut rgb_cache,
                options,
                stash,
            );
            project.layers.push(layer);
        }
    }

    // Fallback to composite canvas if the PSD had no pixel layers
    if project.layers.is_empty() {
        let mut base = PatternLayer::new("Background", doc_w, doc_h);
        if let Some(pixels) = psd.canvas.as_ref().or(psd.image_data.as_ref()) {
            map_pixel_data_to_layer(
                pixels,
                0,
                0,
                doc_w,
                doc_h,
                &mut base,
                &mut project,
                &matcher,
                &mut rgb_cache,
                options,
                stash,
            );
        }
        project.layers.push(base);
    }

    project.active_layer = project.layers.len().saturating_sub(1);
    Ok(project)
}

fn collect_leaf_layers<'a>(
    layers: &'a [Layer],
    current_group: Option<&str>,
    parent_visible: bool,
    parent_opacity: f32,
    out: &mut Vec<(Option<String>, String, bool, f32, i32, i32, &'a PixelData)>,
) {
    for (idx, layer) in layers.iter().enumerate() {
        let raw_name = layer
            .additional_info
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Layer {}", idx + 1));
        let visible = parent_visible && !layer.hidden.unwrap_or(false);
        let op = layer
            .opacity
            .map(|o| {
                // ag-psd stores opacity as 0.0..=1.0 (or 0..=255 in some versions)
                if o > 1.0 {
                    (o / 255.0) as f32
                } else {
                    o as f32
                }
            })
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        let effective_opacity = parent_opacity * op;

        if let Some(children) = &layer.children {
            let next_group = match current_group {
                Some(g) => format!("{g} / {raw_name}"),
                None => raw_name,
            };
            collect_leaf_layers(
                children,
                Some(&next_group),
                visible,
                effective_opacity,
                out,
            );
        } else if let Some(pixels) = layer.canvas.as_ref().or(layer.image_data.as_ref()) {
            let left = layer.left.unwrap_or(0.0).round() as i32;
            let top = layer.top.unwrap_or(0.0).round() as i32;
            out.push((
                current_group.map(|s| s.to_string()),
                raw_name,
                visible,
                effective_opacity,
                left,
                top,
                pixels,
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn map_pixel_data_to_layer(
    pixels: &PixelData,
    left: i32,
    top: i32,
    doc_w: u32,
    doc_h: u32,
    layer: &mut PatternLayer,
    project: &mut Project,
    matcher: &ColorMatcher<'_>,
    rgb_cache: &mut HashMap<[u8; 3], PaletteIndex>,
    options: &PsdImportOptions,
    stash: Option<&Stash>,
) {
    let pw = pixels.width as usize;
    let ph = pixels.height as usize;
    if pixels.data.len() < pw * ph * 4 {
        return;
    }

    for py in 0..ph {
        let dy = top + py as i32;
        if dy < 0 || dy >= doc_h as i32 {
            continue;
        }
        for px in 0..pw {
            let dx = left + px as i32;
            if dx < 0 || dx >= doc_w as i32 {
                continue;
            }
            let off = (py * pw + px) * 4;
            let r = pixels.data[off];
            let g = pixels.data[off + 1];
            let b = pixels.data[off + 2];
            let a = pixels.data[off + 3];
            if a < options.alpha_threshold {
                continue;
            }

            let rgb = [r, g, b];
            let pal_idx = if let Some(&cached) = rgb_cache.get(&rgb) {
                cached
            } else {
                let filter = match (options.owned_only, stash) {
                    (true, Some(s)) => MatchFilter::OwnedOnly {
                        stash: s,
                        cotton_only: options.cotton_only,
                    },
                    _ if options.cotton_only => MatchFilter::StrandedCottonOnly,
                    _ => MatchFilter::AllCatalog,
                };
                let best = matcher
                    .best(rgb, filter)
                    .or_else(|| matcher.best(rgb, MatchFilter::StrandedCottonOnly))
                    .expect("DMC catalog is non-empty");
                let idx = project.ensure_palette_thread(best.thread.id.clone());
                rgb_cache.insert(rgb, idx);
                idx
            };

            let cell_idx = (dy as u32 * doc_w + dx as u32) as usize;
            layer.cells[cell_idx] = StitchCell::Full(pal_idx);
        }
    }
}
