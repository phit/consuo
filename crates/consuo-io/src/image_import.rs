use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

use anyhow::{Context, Result};
use consuo_core::{
    ColorMatcher, MatchFilter, PaletteIndex, Project, ReferenceImage, Stash, StitchCell,
    ThreadCatalog, encode_base64,
};
use image::imageops::FilterType;
use image::{ImageFormat, RgbaImage};

/// Loads any raster image (PNG, JPG, WebP, BMP) into a self-contained `ReferenceImage`
/// suitable for tracing underlays/overlays in the Design Studio.
pub fn load_reference_image(path: &Path) -> Result<ReferenceImage> {
    let dyn_img = image::open(path)
        .with_context(|| format!("failed to open reference image {}", path.display()))?;
    let mut png_bytes = Cursor::new(Vec::new());
    dyn_img
        .write_to(&mut png_bytes, ImageFormat::Png)
        .context("failed to encode reference image as PNG")?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Reference Image")
        .to_string();
    Ok(ReferenceImage {
        name,
        visible: true,
        opacity: 0.45,
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 1.0,
        above_stitches: false,
        png_base64: encode_base64(png_bytes.get_ref()),
    })
}

#[derive(Debug, Clone)]
pub struct ImageImportOptions {
    pub title: String,
    /// If `Some((w, h))`, resizes the image using Nearest (pixel art) or Lanczos3.
    pub target_size: Option<(u32, u32)>,
    pub pixel_art_mode: bool,
    pub alpha_threshold: u8,
    pub cotton_only: bool,
    pub owned_only: bool,
}

impl Default for ImageImportOptions {
    fn default() -> Self {
        Self {
            title: "Imported Pattern".to_string(),
            target_size: None,
            pixel_art_mode: true,
            alpha_threshold: 128,
            cotton_only: true,
            owned_only: false,
        }
    }
}

pub fn import_image_file(
    path: &Path,
    options: &ImageImportOptions,
    stash: Option<&Stash>,
) -> Result<Project> {
    let dyn_img = image::open(path)
        .with_context(|| format!("failed to open image {}", path.display()))?;
    let rgba = dyn_img.to_rgba8();
    Ok(import_rgba_image(&rgba, options, stash))
}

pub fn import_rgba_image(
    rgba: &RgbaImage,
    options: &ImageImportOptions,
    stash: Option<&Stash>,
) -> Project {
    let working = if let Some((tw, th)) = options.target_size {
        let filter = if options.pixel_art_mode {
            FilterType::Nearest
        } else {
            FilterType::Lanczos3
        };
        image::imageops::resize(rgba, tw.max(1), th.max(1), filter)
    } else {
        rgba.clone()
    };

    let (w, h) = working.dimensions();
    let mut project = Project::new(options.title.clone(), w, h);
    let catalog = ThreadCatalog::global();
    let matcher = ColorMatcher::new(catalog);

    // Cache RGB -> PaletteIndex for instant pixel-art mapping.
    let mut rgb_cache: HashMap<[u8; 3], PaletteIndex> = HashMap::new();

    for y in 0..h {
        for x in 0..w {
            let px = working.get_pixel(x, y).0;
            if px[3] < options.alpha_threshold {
                continue;
            }
            let rgb = [px[0], px[1], px[2]];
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
            let cell_idx = project.cell_index(x, y);
            project.layers[0].cells[cell_idx] = StitchCell::Full(pal_idx);
        }
    }

    project
}
