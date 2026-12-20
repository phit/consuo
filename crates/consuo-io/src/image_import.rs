use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

use anyhow::{Context, Result};
use consuo_core::{
    ColorMatcher, MatchFilter, PaletteIndex, Project, ReferenceImage, Stash, StitchCell,
    ThreadCatalog, ThreadId, encode_base64,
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
    /// Optional cap on the number of distinct DMC colors in the imported pattern.
    pub max_colors: Option<usize>,
    /// Enable Floyd-Steinberg error-diffusion dithering when mapping to DMC colors.
    pub dither: bool,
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
            max_colors: None,
            dither: false,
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

    // Optional Pass 1: if max_colors is set, collect top-K most frequent DMC threads first
    let restricted_ids: Option<Vec<ThreadId>> = if let Some(max_k) = options.max_colors {
        let mut freq: HashMap<ThreadId, usize> = HashMap::new();
        let mut tmp_cache: HashMap<[u8; 3], ThreadId> = HashMap::new();
        for y in 0..h {
            for x in 0..w {
                let px = working.get_pixel(x, y).0;
                if px[3] < options.alpha_threshold {
                    continue;
                }
                let rgb = [px[0], px[1], px[2]];
                let tid = tmp_cache
                    .entry(rgb)
                    .or_insert_with(|| {
                        let filter = match (options.owned_only, stash) {
                            (true, Some(s)) => MatchFilter::OwnedOnly {
                                stash: s,
                                cotton_only: options.cotton_only,
                            },
                            _ if options.cotton_only => MatchFilter::StrandedCottonOnly,
                            _ => MatchFilter::AllCatalog,
                        };
                        matcher
                            .best(rgb, filter)
                            .or_else(|| matcher.best(rgb, MatchFilter::StrandedCottonOnly))
                            .expect("DMC catalog is non-empty")
                            .thread
                            .id
                            .clone()
                    })
                    .clone();
                *freq.entry(tid).or_insert(0) += 1;
            }
        }
        let mut ranked: Vec<(ThreadId, usize)> = freq.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1));
        ranked.truncate(max_k.max(1));
        Some(ranked.into_iter().map(|(id, _)| id).collect())
    } else {
        None
    };

    // Working float RGB buffer for optional Floyd-Steinberg dithering
    let mut err_buf: Vec<[f32; 3]> = if options.dither {
        working
            .pixels()
            .map(|p| [p.0[0] as f32, p.0[1] as f32, p.0[2] as f32])
            .collect()
    } else {
        Vec::new()
    };

    // Cache RGB -> (PaletteIndex, matched_rgb) for fast mapping
    let mut rgb_cache: HashMap<[u8; 3], (PaletteIndex, [u8; 3])> = HashMap::new();

    for y in 0..h {
        for x in 0..w {
            let px = working.get_pixel(x, y).0;
            if px[3] < options.alpha_threshold {
                continue;
            }
            let rgb = if options.dither {
                let f = err_buf[(y * w + x) as usize];
                [
                    f[0].round().clamp(0.0, 255.0) as u8,
                    f[1].round().clamp(0.0, 255.0) as u8,
                    f[2].round().clamp(0.0, 255.0) as u8,
                ]
            } else {
                [px[0], px[1], px[2]]
            };

            let (pal_idx, matched_rgb) = if let Some(&cached) = rgb_cache.get(&rgb) {
                cached
            } else {
                let filter = if let Some(ref ids) = restricted_ids {
                    MatchFilter::RestrictedPalette(ids)
                } else {
                    match (options.owned_only, stash) {
                        (true, Some(s)) => MatchFilter::OwnedOnly {
                            stash: s,
                            cotton_only: options.cotton_only,
                        },
                        _ if options.cotton_only => MatchFilter::StrandedCottonOnly,
                        _ => MatchFilter::AllCatalog,
                    }
                };
                let best = matcher
                    .best(rgb, filter)
                    .or_else(|| matcher.best(rgb, MatchFilter::StrandedCottonOnly))
                    .expect("DMC catalog is non-empty");
                let idx = project.ensure_palette_thread(best.thread.id.clone());
                let entry = (idx, best.thread.rgb);
                rgb_cache.insert(rgb, entry);
                entry
            };

            if options.dither {
                let cur = err_buf[(y * w + x) as usize];
                let err = [
                    cur[0] - matched_rgb[0] as f32,
                    cur[1] - matched_rgb[1] as f32,
                    cur[2] - matched_rgb[2] as f32,
                ];
                let diffuse = |buf: &mut [[f32; 3]], nx: i32, ny: i32, weight: f32| {
                    if nx >= 0 && ny >= 0 && (nx as u32) < w && (ny as u32) < h {
                        let i = (ny as u32 * w + nx as u32) as usize;
                        buf[i][0] += err[0] * weight;
                        buf[i][1] += err[1] * weight;
                        buf[i][2] += err[2] * weight;
                    }
                };
                let ix = x as i32;
                let iy = y as i32;
                diffuse(&mut err_buf, ix + 1, iy, 7.0 / 16.0);
                diffuse(&mut err_buf, ix - 1, iy + 1, 3.0 / 16.0);
                diffuse(&mut err_buf, ix, iy + 1, 5.0 / 16.0);
                diffuse(&mut err_buf, ix + 1, iy + 1, 1.0 / 16.0);
            }

            let cell_idx = project.cell_index(x, y);
            project.layers[0].cells[cell_idx] = StitchCell::Full(pal_idx);
        }
    }

    project
}
