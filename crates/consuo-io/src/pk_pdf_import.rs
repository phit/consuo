use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use consuo_core::{
    ColorMatcher, MatchFilter, PaletteIndex, Project, StitchCell, ThreadCatalog, ThreadId,
};
use lopdf::content::Content;
use lopdf::{Document, Object};

#[derive(Debug, Clone)]
struct TextItem {
    x: f32,
    y: f32,
    font_name: String,
    text: String,
    /// Fill color of the most recent small rectangle covering `(x, y)` (for color-block charts).
    cell_bg_rgb: Option<[u8; 3]>,
}

#[derive(Debug, Clone)]
struct PageExtracted {
    items: Vec<TextItem>,
    /// Bounding box of drawn grid lines/rects on this page, if any.
    grid_line_bbox: Option<(f32, f32, f32, f32)>,
}

/// Imports a Pattern Keeper-compatible vector PDF chart (WinStitch, MacStitch, FlossCross,
/// PCStitch, Stitchly, Cross Stitch Saga, etc.).
pub fn import_pattern_keeper_pdf(path: &Path) -> Result<Project> {
    let doc = Document::load(path)
        .with_context(|| format!("failed to load PDF {}", path.display()))?;
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported PDF")
        .to_string();

    let pages = doc.get_pages();
    if pages.is_empty() {
        bail!("PDF contains no pages");
    }

    let mut page_data: Vec<PageExtracted> = Vec::with_capacity(pages.len());
    for (&_page_num, &page_id) in &pages {
        page_data.push(extract_page(&doc, page_id)?);
    }

    // Optional declared pattern size from cover/legend text (e.g. "Pattern size: 41 x 109" or "119 x 109 stitches")
    let declared_size = detect_declared_pattern_size(&page_data);

    // 1. Parse Legend pages/regions
    let mut symbol_to_thread: HashMap<String, ThreadId> = HashMap::new();
    let mut symbol_font_names: HashSet<String> = HashSet::new();
    let mut legend_threads_only: Vec<ThreadId> = Vec::new();
    // Per-page legend exclusion regions: (min_x, max_x, min_y, max_y)
    let mut legend_regions: HashMap<usize, Vec<(f32, f32, f32, f32)>> = HashMap::new();
    let mut legend_only_pages: HashSet<usize> = HashSet::new();

    for (p_idx, pd) in page_data.iter().enumerate() {
        let items = &pd.items;
        let mut found_rows: Vec<(f32, f32, f32, f32)> = Vec::new();

        // Check if page declares a DMC table ("Colors: DMC" + "Number" column header)
        let page_mentions_dmc = items
            .iter()
            .any(|it| it.text.to_ascii_uppercase().contains("DMC"));
        let number_col_x: Option<(f32, f32)> = items
            .iter()
            .find(|it| it.text.trim().eq_ignore_ascii_case("Number"))
            .map(|it| (it.x, it.y));

        // Pass 1a: Explicit "DMC <code>", "DMC-<code>", "DMC" + right code, or left code + "DMC..."
        for item in items {
            let trimmed = item.text.trim();
            let mut anchor_x = item.x;
            let tid_opt = parse_dmc_label(trimmed).or_else(|| {
                let upper = trimmed.to_ascii_uppercase();
                if upper == "DMC" || upper.starts_with("DMC ") {
                    // Try code immediately to the right
                    let right = items
                        .iter()
                        .filter(|other| {
                            other.x > item.x + 2.0
                                && other.x < item.x + 80.0
                                && (other.y - item.y).abs() <= 4.5
                                && !other.text.trim().is_empty()
                        })
                        .min_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
                        .and_then(|c| parse_bare_dmc_code(c.text.trim()));
                    if right.is_some() {
                        return right;
                    }
                    // Try code immediately to the left (e.g. "413 | DMC Stranded")
                    let left = items
                        .iter()
                        .filter(|other| {
                            other.x < item.x - 4.0
                                && other.x > item.x - 100.0
                                && (other.y - item.y).abs() <= 4.5
                                && !other.text.trim().is_empty()
                        })
                        .max_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
                    if let Some(c) = left {
                        if let Some(tid) = parse_bare_dmc_code(c.text.trim()) {
                            anchor_x = c.x;
                            return Some(tid);
                        }
                    }
                    None
                } else {
                    None
                }
            });

            if let Some(tid) = tid_opt {
                // Find leftmost token on the same Y row to the left of `anchor_x`
                let sym_candidate = items
                    .iter()
                    .filter(|other| {
                        other.x < anchor_x - 4.0
                            && (anchor_x - other.x) < 120.0
                            && (other.y - item.y).abs() <= 4.5
                            && !other.text.trim().is_empty()
                    })
                    .min_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));

                if let Some(sym) = sym_candidate {
                    let key = sym.text.trim().to_string();
                    if !key.is_empty() {
                        if sym.font_name != item.font_name {
                            symbol_font_names.insert(sym.font_name.clone());
                        }
                        symbol_to_thread.insert(key, tid);
                        found_rows.push((
                            sym.x - 8.0,
                            item.x + 120.0,
                            item.y - 6.0,
                            item.y + 6.0,
                        ));
                    }
                }
            }
        }

        // Pass 1b: Columnar legend ("Number" header on a page mentioning DMC, bare numeric codes below it)
        if found_rows.is_empty() && page_mentions_dmc {
            if let Some((num_x, num_y)) = number_col_x {
                for item in items {
                    if item.y < num_y - 4.0 && (item.x - num_x).abs() <= 30.0 {
                        if let Some(tid) = parse_bare_dmc_code(item.text.trim()) {
                            let sym_candidate = items
                                .iter()
                                .filter(|other| {
                                    other.x < item.x - 10.0
                                        && (other.y - item.y).abs() <= 6.0
                                        && !other.text.trim().is_empty()
                                })
                                .min_by(|a, b| {
                                    a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal)
                                });
                            if let Some(sym) = sym_candidate {
                                let key = sym.text.trim().to_string();
                                if !key.is_empty() {
                                    if sym.font_name != item.font_name {
                                        symbol_font_names.insert(sym.font_name.clone());
                                    }
                                    symbol_to_thread.insert(key, tid.clone());
                                }
                            } else if !legend_threads_only.contains(&tid) {
                                legend_threads_only.push(tid);
                            }
                            found_rows.push((0.0, 600.0, item.y - 8.0, item.y + 8.0));
                        }
                    }
                }
            }
        }

        if found_rows.len() >= 2 {
            // Only mark the entire page as legend-only if it doesn't also hold a large stitch chart
            let total_items = items.len();
            if total_items < found_rows.len() * 12 + 100 {
                legend_only_pages.insert(p_idx);
            } else {
                legend_regions.insert(p_idx, found_rows);
            }
        }
    }

    // If legend symbols were raster images (no text symbols in legend, only DMC list),
    // infer symbol_to_thread by matching each chart symbol's cell background RGB against `legend_threads_only`!
    if symbol_to_thread.is_empty() && !legend_threads_only.is_empty() {
        let mut font_counts: HashMap<String, usize> = HashMap::new();
        for (p_idx, pd) in page_data.iter().enumerate() {
            if legend_only_pages.contains(&p_idx) {
                continue;
            }
            for it in &pd.items {
                if it.cell_bg_rgb.is_some() {
                    *font_counts.entry(it.font_name.clone()).or_default() += 1;
                }
            }
        }
        if let Some((dominant_font, _)) = font_counts.into_iter().max_by_key(|(_, c)| *c) {
            symbol_font_names.insert(dominant_font.clone());
            // Average RGB per symbol key
            let mut rgb_sums: HashMap<String, ([u64; 3], u64)> = HashMap::new();
            for (p_idx, pd) in page_data.iter().enumerate() {
                if legend_only_pages.contains(&p_idx) {
                    continue;
                }
                for it in &pd.items {
                    if it.font_name == dominant_font {
                        if let Some(rgb) = it.cell_bg_rgb {
                            let key = it.text.trim().to_string();
                            if !key.is_empty() {
                                let e = rgb_sums.entry(key).or_insert(([0; 3], 0));
                                e.0[0] += rgb[0] as u64;
                                e.0[1] += rgb[1] as u64;
                                e.0[2] += rgb[2] as u64;
                                e.1 += 1;
                            }
                        }
                    }
                }
            }
            let matcher = ColorMatcher::global();
            // 1-to-1 greedy bipartite assignment by lowest CIEDE2000 delta_e so distinct glyphs
            // map to distinct legend threads instead of colliding on nearby shades.
            let mut pairs: Vec<(f32, String, ThreadId)> = Vec::new();
            for (sym_key, (sum, cnt)) in &rgb_sums {
                let avg = [
                    (sum[0] / cnt) as u8,
                    (sum[1] / cnt) as u8,
                    (sum[2] / cnt) as u8,
                ];
                let matches = matcher.nearest(
                    avg,
                    MatchFilter::RestrictedPalette(&legend_threads_only),
                    legend_threads_only.len(),
                );
                for m in matches {
                    pairs.push((m.delta_e, sym_key.clone(), m.thread.id.clone()));
                }
            }
            pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut used_threads: HashSet<ThreadId> = HashSet::new();
            for (_de, sym_key, tid) in &pairs {
                if !symbol_to_thread.contains_key(sym_key) && !used_threads.contains(tid) {
                    symbol_to_thread.insert(sym_key.clone(), tid.clone());
                    used_threads.insert(tid.clone());
                }
            }
            // Any remaining glyphs (if chart has more glyphs than legend rows) get best match
            for (sym_key, (sum, cnt)) in rgb_sums {
                if !symbol_to_thread.contains_key(&sym_key) {
                    let avg = [
                        (sum[0] / cnt) as u8,
                        (sum[1] / cnt) as u8,
                        (sum[2] / cnt) as u8,
                    ];
                    if let Some(m) =
                        matcher.best(avg, MatchFilter::RestrictedPalette(&legend_threads_only))
                    {
                        symbol_to_thread.insert(sym_key, m.thread.id.clone());
                    }
                }
            }
        }
    }

    if symbol_to_thread.is_empty() {
        let sample: Vec<String> = page_data
            .last()
            .map(|pd| {
                pd.items
                    .iter()
                    .take(25)
                    .map(|i| format!("({:.1},{:.1} {} {:?})", i.x, i.y, i.font_name, i.text))
                    .collect()
            })
            .unwrap_or_default();
        bail!(
            "No DMC color key / legend found in PDF (last page sample: {})",
            sample.join(", ")
        );
    }

    let is_in_legend_region = |p_idx: usize, it: &TextItem| -> bool {
        if let Some(regs) = legend_regions.get(&p_idx) {
            regs.iter().any(|&(x0, x1, y0, y1)| {
                it.x >= x0 && it.x <= x1 && it.y >= y0 && it.y <= y1
            })
        } else {
            false
        }
    };

    let is_symbol_item = |p_idx: usize, it: &TextItem| -> bool {
        if is_in_legend_region(p_idx, it) {
            return false;
        }
        let trimmed = it.text.trim();
        if !symbol_to_thread.contains_key(trimmed) {
            return false;
        }
        if !symbol_font_names.is_empty() {
            symbol_font_names.contains(&it.font_name)
        } else {
            true
        }
    };

    // 2. Calibrate grid spacing across chart pages using 10, 20, 30... ruler numbers
    let mut global_cell_w: Option<f32> = None;
    let mut global_cell_h: Option<f32> = None;

    struct PageGrid {
        page_idx: usize,
        x_rulers: Vec<(f32, i32)>,
        y_rulers: Vec<(f32, i32)>,
        ruler_top_y: f32,
        ruler_left_x: f32,
    }

    let mut ruled_pages: Vec<PageGrid> = Vec::new();
    for (p_idx, pd) in page_data.iter().enumerate() {
        if legend_only_pages.contains(&p_idx) {
            continue;
        }
        let numeric_rulers: Vec<&TextItem> = pd
            .items
            .iter()
            .filter(|it| {
                if is_in_legend_region(p_idx, it) {
                    return false;
                }
                if symbol_font_names.contains(&it.font_name) {
                    return false;
                }
                if let Ok(n) = it.text.trim().parse::<i32>() {
                    n > 0 && n % 10 == 0 && n <= 1000
                } else {
                    false
                }
            })
            .collect();

        if numeric_rulers.is_empty() {
            continue;
        }

        let max_y = numeric_rulers
            .iter()
            .map(|it| it.y)
            .fold(f32::NEG_INFINITY, f32::max);
        let mut x_rulers: Vec<(f32, i32)> = numeric_rulers
            .iter()
            .filter(|it| (it.y - max_y).abs() <= 5.0)
            .filter_map(|it| Some((it.x, it.text.trim().parse::<i32>().ok()?)))
            .collect();
        x_rulers.sort_by(|a, b| a.1.cmp(&b.1));
        x_rulers.dedup_by_key(|r| r.1);

        let min_x = numeric_rulers
            .iter()
            .filter(|it| (it.y - max_y).abs() > 5.0)
            .map(|it| it.x)
            .fold(f32::INFINITY, f32::min);
        let mut y_rulers: Vec<(f32, i32)> = numeric_rulers
            .iter()
            .filter(|it| (it.y - max_y).abs() > 5.0 && (it.x - min_x).abs() <= 14.0)
            .filter_map(|it| Some((it.y, it.text.trim().parse::<i32>().ok()?)))
            .collect();
        y_rulers.sort_by(|a, b| a.1.cmp(&b.1));
        y_rulers.dedup_by_key(|r| r.1);

        if global_cell_w.is_none() && x_rulers.len() >= 2 {
            let (x0, c0) = x_rulers[0];
            let (x1, c1) = x_rulers[x_rulers.len() - 1];
            if c1 > c0 {
                global_cell_w = Some((x1 - x0) / (c1 - c0) as f32);
            }
        }
        if global_cell_h.is_none() && y_rulers.len() >= 2 {
            let (y0, r0) = y_rulers[0];
            let (y1, r1) = y_rulers[y_rulers.len() - 1];
            if r1 > r0 {
                global_cell_h = Some((y0 - y1) / (r1 - r0) as f32);
            }
        }

        if !x_rulers.is_empty() && !y_rulers.is_empty() {
            ruled_pages.push(PageGrid {
                page_idx: p_idx,
                x_rulers,
                y_rulers,
                ruler_top_y: max_y,
                ruler_left_x: min_x,
            });
        }
    }

    let mut stitches: Vec<(u32, u32, ThreadId)> = Vec::new();
    let mut max_col = declared_size.map(|(w, _)| w).unwrap_or(0);
    let mut max_row = declared_size.map(|(_, h)| h).unwrap_or(0);

    if !ruled_pages.is_empty() && (global_cell_w.is_some() || global_cell_h.is_some()) {
        // 3a. Ruled extraction
        let cell_w = global_cell_w.or(global_cell_h).unwrap();
        let cell_h = global_cell_h.unwrap_or(cell_w);

        for pg in &ruled_pages {
            let (rx, rcol) = pg.x_rulers[0];
            let (ry, rrow) = pg.y_rulers[0];
            let grid_x0 = rx - (rcol as f32) * cell_w;
            let grid_y0 = ry + (rrow as f32) * cell_h;

            if let Some(&(_, max_c)) = pg.x_rulers.last() {
                max_col = max_col.max(max_c as u32);
            }
            if let Some(&(_, max_r)) = pg.y_rulers.last() {
                max_row = max_row.max(max_r as u32);
            }

            for item in &page_data[pg.page_idx].items {
                if !is_symbol_item(pg.page_idx, item) {
                    continue;
                }
                if symbol_font_names.is_empty()
                    && (item.y >= pg.ruler_top_y - 2.0 || item.x <= pg.ruler_left_x + 2.0)
                {
                    continue;
                }

                let trimmed = item.text.trim();
                let Some(tid) = symbol_to_thread.get(trimmed) else {
                    continue;
                };

                let col = ((item.x - grid_x0) / cell_w).floor() as i32;
                let row = ((grid_y0 - item.y) / cell_h).floor() as i32;

                if col >= 0 && row >= 0 && col < 1000 && row < 1000 {
                    let cx = col as u32;
                    let cy = row as u32;
                    max_col = max_col.max(cx + 1);
                    max_row = max_row.max(cy + 1);
                    stitches.push((cx, cy, tid.clone()));
                }
            }
        }
    } else {
        // 3b. Ruler-free fallback (PCStitch single-page & Stitchly multi-section charts)
        let mut chart_page_indices: Vec<usize> = Vec::new();
        let mut all_xs: Vec<f32> = Vec::new();
        let mut all_ys: Vec<f32> = Vec::new();
        for (p_idx, pd) in page_data.iter().enumerate() {
            if legend_only_pages.contains(&p_idx) {
                continue;
            }
            let syms: Vec<&TextItem> = pd
                .items
                .iter()
                .filter(|it| is_symbol_item(p_idx, it))
                .collect();
            if syms.len() >= 10 {
                chart_page_indices.push(p_idx);
                for s in &syms {
                    all_xs.push(s.x);
                    all_ys.push(s.y);
                }
            }
        }

        let cell_w = infer_grid_step(&all_xs)
            .or_else(|| infer_grid_step(&all_ys))
            .ok_or_else(|| anyhow!("Could not calibrate grid cell width from PDF rulers or symbol spacing"))?;
        let cell_h = infer_grid_step(&all_ys).unwrap_or(cell_w);

        let mut row_offset = 0i32;
        for &p_idx in &chart_page_indices {
            let pd = &page_data[p_idx];
            let syms: Vec<&TextItem> = pd
                .items
                .iter()
                .filter(|it| is_symbol_item(p_idx, it))
                .collect();
            let sym_min_x = syms.iter().map(|s| s.x).fold(f32::INFINITY, f32::min);
            let sym_max_y = syms.iter().map(|s| s.y).fold(f32::NEG_INFINITY, f32::max);
            let sym_min_y = syms.iter().map(|s| s.y).fold(f32::INFINITY, f32::min);

            // Prefer drawn grid bbox when available on multi-page sections
            let (origin_x, origin_y, page_rows) = if chart_page_indices.len() > 1 {
                if let Some((lx0, _lx1, ly0, ly1)) = pd.grid_line_bbox {
                    let gx0 = if lx0 < sym_min_x && (sym_min_x - lx0) < cell_w * 40.0 {
                        lx0
                    } else {
                        sym_min_x - cell_w * 0.2
                    };
                    let gy0 = if ly1 > sym_max_y && (ly1 - sym_max_y) < cell_h * 40.0 {
                        ly1
                    } else {
                        sym_max_y + cell_h * 0.2
                    };
                    let rows = ((gy0 - ly0) / cell_h).round().max(1.0) as i32;
                    (gx0, gy0, rows)
                } else {
                    let rows = ((sym_max_y - sym_min_y) / cell_h).round() as i32 + 1;
                    (sym_min_x - cell_w * 0.2, sym_max_y + cell_h * 0.2, rows)
                }
            } else {
                let rows = ((sym_max_y - sym_min_y) / cell_h).round() as i32 + 1;
                (sym_min_x - cell_w * 0.2, sym_max_y + cell_h * 0.2, rows)
            };

            for s in syms {
                let Some(tid) = symbol_to_thread.get(s.text.trim()) else {
                    continue;
                };
                let col = ((s.x - origin_x) / cell_w).round() as i32;
                let row = ((origin_y - s.y) / cell_h).round() as i32 + row_offset;
                if col >= 0 && row >= 0 && col < 1000 && row < 1000 {
                    let cx = col as u32;
                    let cy = row as u32;
                    max_col = max_col.max(cx + 1);
                    max_row = max_row.max(cy + 1);
                    stitches.push((cx, cy, tid.clone()));
                }
            }
            row_offset += page_rows;
        }
    }

    if stitches.is_empty() {
        bail!(
            "Found DMC legend ({} colors) but no stitch symbols matched on chart pages",
            symbol_to_thread.len()
        );
    }

    let width = max_col.max(1);
    let height = max_row.max(1);
    let mut project = Project::new(title, width, height);

    let mut thread_to_pal: HashMap<ThreadId, PaletteIndex> = HashMap::new();
    for (x, y, tid) in stitches {
        let pal_idx = *thread_to_pal
            .entry(tid.clone())
            .or_insert_with(|| project.ensure_palette_thread(tid));
        if project.in_bounds(x, y) {
            let idx = project.cell_index(x, y);
            project.layers[0].cells[idx] = StitchCell::Full(pal_idx);
        }
    }

    Ok(project)
}

fn infer_grid_step(coords: &[f32]) -> Option<f32> {
    if coords.len() < 4 {
        return None;
    }
    let mut sorted = coords.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // Collapse coordinates within 0.6pt into unique grid lines
    let mut unique: Vec<f32> = Vec::new();
    for v in sorted {
        if let Some(&last) = unique.last() {
            if (v - last).abs() < 0.6 {
                continue;
            }
        }
        unique.push(v);
    }
    // Bin positive adjacent diffs at 0.2pt resolution and pick the modal step >= 2.0pt
    let mut bins: HashMap<i32, (usize, f32)> = HashMap::new();
    for w in unique.windows(2) {
        let d = w[1] - w[0];
        if (2.0..=30.0).contains(&d) {
            let key = (d * 5.0).round() as i32;
            let e = bins.entry(key).or_insert((0, 0.0));
            e.0 += 1;
            e.1 += d;
        }
    }
    bins.into_values()
        .max_by_key(|&(cnt, _)| cnt)
        .map(|(cnt, sum)| sum / cnt as f32)
}

fn detect_declared_pattern_size(pages: &[PageExtracted]) -> Option<(u32, u32)> {
    for pd in pages {
        for it in &pd.items {
            let lower = it.text.to_ascii_lowercase();
            if lower.contains("pattern size") || lower.contains("stitches") {
                // Find `<w> x <h>` inside the string
                let tokens: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).collect();
                for win in tokens.windows(3) {
                    if win[1] == "x" {
                        if let (Ok(w), Ok(h)) = (win[0].parse::<u32>(), win[2].parse::<u32>()) {
                            if (5..=1000).contains(&w) && (5..=1000).contains(&h) {
                                return Some((w, h));
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn parse_dmc_label(text: &str) -> Option<ThreadId> {
    let trimmed = text.trim();
    let rest = trimmed
        .strip_prefix("DMC")
        .or_else(|| trimmed.strip_prefix("dmc"))?
        .trim_start_matches(|c: char| c.is_whitespace() || c == '-' || c == ':');
    if rest.is_empty() {
        return None;
    }
    let raw_code = rest.split_whitespace().next()?;
    parse_bare_dmc_code(raw_code).or_else(|| {
        let norm = normalize_dmc_code(raw_code);
        (!norm.is_empty() && norm.chars().any(|c| c.is_ascii_digit())).then(|| ThreadId::dmc(norm))
    })
}

fn parse_bare_dmc_code(raw_code: &str) -> Option<ThreadId> {
    let normalized = normalize_dmc_code(raw_code);
    if normalized.is_empty() {
        return None;
    }
    let catalog = ThreadCatalog::global();
    if let Some(color) = catalog.find_dmc_cotton(&normalized) {
        return Some(color.id.clone());
    }
    // Also try 2-digit zero-padded form ("6" -> "06") and White/Blanc alias
    if normalized.len() == 1 && normalized.chars().all(|c| c.is_ascii_digit()) {
        let padded = format!("0{normalized}");
        if let Some(color) = catalog.find_dmc_cotton(&padded) {
            return Some(color.id.clone());
        }
    }
    if normalized.eq_ignore_ascii_case("White") {
        if let Some(color) = catalog.find_dmc_cotton("Blanc") {
            return Some(color.id.clone());
        }
    }
    let lower = normalized.to_lowercase();
    if let Some(color) = catalog
        .all()
        .iter()
        .find(|c| c.id.code.to_lowercase() == lower)
    {
        return Some(color.id.clone());
    }
    None
}

fn normalize_dmc_code(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches(|c: char| c == ',' || c == ';');
    if trimmed.eq_ignore_ascii_case("BLANC") {
        return "Blanc".to_string();
    }
    if trimmed.eq_ignore_ascii_case("WHITE") {
        return "White".to_string();
    }
    if trimmed.eq_ignore_ascii_case("ECRU") {
        return "Ecru".to_string();
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        let stripped = trimmed.trim_start_matches('0');
        if stripped.is_empty() {
            "0".to_string()
        } else {
            stripped.to_string()
        }
    } else {
        trimmed.to_string()
    }
}

fn extract_page(doc: &Document, page_id: lopdf::ObjectId) -> Result<PageExtracted> {
    let fonts = doc.get_page_fonts(page_id).unwrap_or_default();
    let base_fonts: HashMap<String, String> = fonts
        .iter()
        .map(|(name, dict)| {
            let alias = String::from_utf8_lossy(name).to_string();
            let base = dict
                .get(b"BaseFont")
                .ok()
                .and_then(|o| o.as_name().ok())
                .map(|b| String::from_utf8_lossy(b).to_string())
                .unwrap_or_else(|| alias.clone());
            (alias, base)
        })
        .collect();
    let encodings: HashMap<String, lopdf::Encoding<'_>> = fonts
        .iter()
        .filter_map(|(name, dict)| {
            let enc = dict.get_font_encoding(doc).ok()?;
            Some((String::from_utf8_lossy(name).to_string(), enc))
        })
        .collect();
    let cmaps: HashMap<String, HashMap<u16, String>> = fonts
        .iter()
        .filter_map(|(name, dict)| {
            let map = parse_font_to_unicode(doc, dict)?;
            Some((String::from_utf8_lossy(name).to_string(), map))
        })
        .collect();

    let content_bytes = doc.get_page_content(page_id)?;
    let content = Content::decode(&content_bytes)?;

    let mut items = Vec::new();
    let mut cur_font = String::new();
    let mut cur_font_size: f32 = 10.0;
    let mut tm_scale_x: f32 = 1.0;
    let mut in_text = false;
    let mut tx: f32 = 0.0;
    let mut ty: f32 = 0.0;
    let mut ctm_stack: Vec<[f32; 6]> = Vec::new();
    let mut ctm: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut cur_fill_rgb: Option<[u8; 3]> = None;
    let mut pending_rect: Option<(f32, f32, f32, f32)> = None;
    let mut last_cell_rect: Option<(f32, f32, f32, f32, [u8; 3])> = None;

    let mut line_min_x = f32::INFINITY;
    let mut line_max_x = f32::NEG_INFINITY;
    let mut line_min_y = f32::INFINITY;
    let mut line_max_y = f32::NEG_INFINITY;
    let mut line_count = 0usize;

    for op in content.operations {
        match op.operator.as_str() {
            "q" => ctm_stack.push(ctm),
            "Q" => {
                if let Some(prev) = ctm_stack.pop() {
                    ctm = prev;
                }
            }
            "cm" if op.operands.len() == 6 => {
                let m = [
                    obj_f32(&op.operands[0]),
                    obj_f32(&op.operands[1]),
                    obj_f32(&op.operands[2]),
                    obj_f32(&op.operands[3]),
                    obj_f32(&op.operands[4]),
                    obj_f32(&op.operands[5]),
                ];
                ctm = mul_mat(m, ctm);
            }
            "rg" | "sc" | "scn" if op.operands.len() == 3 => {
                let r = (obj_f32(&op.operands[0]).clamp(0.0, 1.0) * 255.0).round() as u8;
                let g = (obj_f32(&op.operands[1]).clamp(0.0, 1.0) * 255.0).round() as u8;
                let b = (obj_f32(&op.operands[2]).clamp(0.0, 1.0) * 255.0).round() as u8;
                cur_fill_rgb = Some([r, g, b]);
            }
            "re" if op.operands.len() == 4 => {
                let x = obj_f32(&op.operands[0]);
                let y = obj_f32(&op.operands[1]);
                let w = obj_f32(&op.operands[2]);
                let h = obj_f32(&op.operands[3]);
                let (x0, y0) = apply_mat(ctm, x, y);
                let (x1, y1) = apply_mat(ctm, x + w, y + h);
                pending_rect = Some((x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()));
            }
            "f" | "F" | "f*" => {
                if let (Some((rx, ry, rw, rh)), Some(rgb)) = (pending_rect.take(), cur_fill_rgb) {
                    if (2.0..=30.0).contains(&rw) && (2.0..=30.0).contains(&rh) {
                        last_cell_rect = Some((rx, ry, rw, rh, rgb));
                    }
                }
            }
            "m" | "l" if op.operands.len() >= 2 => {
                let (wx, wy) = apply_mat(ctm, obj_f32(&op.operands[0]), obj_f32(&op.operands[1]));
                if wx > 5.0 && wy > 30.0 {
                    line_min_x = line_min_x.min(wx);
                    line_max_x = line_max_x.max(wx);
                    line_min_y = line_min_y.min(wy);
                    line_max_y = line_max_y.max(wy);
                    line_count += 1;
                }
            }
            "BT" => {
                in_text = true;
                tx = 0.0;
                ty = 0.0;
            }
            "ET" => {
                in_text = false;
            }
            "Tf" if op.operands.len() >= 2 => {
                if let Ok(name) = op.operands[0].as_name() {
                    cur_font = String::from_utf8_lossy(name).to_string();
                }
                cur_font_size = obj_f32(&op.operands[1]).abs().max(1.0);
            }
            "Tm" if op.operands.len() >= 6 => {
                tx = obj_f32(&op.operands[4]);
                ty = obj_f32(&op.operands[5]);
                tm_scale_x = obj_f32(&op.operands[0]).abs().max(0.001);
            }
            "Td" | "TD" if op.operands.len() >= 2 => {
                tx += obj_f32(&op.operands[0]);
                ty += obj_f32(&op.operands[1]);
            }
            "Tj" if in_text && !op.operands.is_empty() => {
                let enc = encodings.get(&cur_font);
                let cmap = cmaps.get(&cur_font);
                if let Some(text) = extract_pdf_string(&op.operands[0], enc, cmap) {
                    let (wx, wy) = apply_mat(ctm, tx, ty);
                    let resolved_font = base_fonts
                        .get(&cur_font)
                        .cloned()
                        .unwrap_or_else(|| cur_font.clone());
                    let bg = last_cell_rect.and_then(|(rx, ry, rw, rh, rgb)| {
                        if wx >= rx - 2.0
                            && wx <= rx + rw + 2.0
                            && wy >= ry - 2.0
                            && wy <= ry + rh + 2.0
                        {
                            Some(rgb)
                        } else {
                            None
                        }
                    });
                    items.push(TextItem {
                        x: wx,
                        y: wy,
                        font_name: resolved_font,
                        text,
                        cell_bg_rgb: bg,
                    });
                }
            }
            "TJ" if in_text && !op.operands.is_empty() => {
                let enc = encodings.get(&cur_font);
                let cmap = cmaps.get(&cur_font);
                let resolved_font = base_fonts
                    .get(&cur_font)
                    .cloned()
                    .unwrap_or_else(|| cur_font.clone());
                if let Ok(arr) = op.operands[0].as_array() {
                    let mut cur_x = tx;
                    let mut chunk = String::new();
                    let mut chunk_start_x = cur_x;
                    for el in arr {
                        match el {
                            Object::Integer(_) | Object::Real(_) => {
                                let kern = obj_f32(el);
                                if kern < -400.0 && !chunk.is_empty() {
                                    let (wx, wy) = apply_mat(ctm, chunk_start_x, ty);
                                    items.push(TextItem {
                                        x: wx,
                                        y: wy,
                                        font_name: resolved_font.clone(),
                                        text: std::mem::take(&mut chunk),
                                        cell_bg_rgb: None,
                                    });
                                }
                                cur_x -= (kern / 1000.0) * cur_font_size * tm_scale_x;
                                if chunk.is_empty() {
                                    chunk_start_x = cur_x;
                                }
                            }
                            _ => {
                                if let Some(s) = extract_pdf_string(el, enc, cmap) {
                                    if chunk.is_empty() {
                                        chunk_start_x = cur_x;
                                    }
                                    cur_x +=
                                        s.chars().count() as f32 * cur_font_size * 0.55 * tm_scale_x;
                                    chunk.push_str(&s);
                                }
                            }
                        }
                    }
                    if !chunk.is_empty() {
                        let (wx, wy) = apply_mat(ctm, chunk_start_x, ty);
                        items.push(TextItem {
                            x: wx,
                            y: wy,
                            font_name: resolved_font,
                            text: chunk,
                            cell_bg_rgb: None,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    let grid_line_bbox = (line_count >= 10 && line_max_x > line_min_x && line_max_y > line_min_y)
        .then_some((line_min_x, line_max_x, line_min_y, line_max_y));

    Ok(PageExtracted {
        items,
        grid_line_bbox,
    })
}

fn parse_font_to_unicode(
    doc: &Document,
    font_dict: &lopdf::Dictionary,
) -> Option<HashMap<u16, String>> {
    let to_uni_ref = font_dict.get(b"ToUnicode").ok()?;
    let stream = match to_uni_ref {
        Object::Reference(id) => doc.get_object(*id).ok()?.as_stream().ok()?,
        Object::Stream(s) => s,
        _ => return None,
    };
    let bytes = stream
        .decompressed_content()
        .unwrap_or_else(|_| stream.content.clone());
    let text = String::from_utf8_lossy(&bytes);
    let mut map = HashMap::new();

    let mut rest = text.as_ref();
    while let Some(pos) = rest.find("beginbfchar") {
        rest = &rest[pos + "beginbfchar".len()..];
        let Some(end) = rest.find("endbfchar") else {
            break;
        };
        let block = &rest[..end];
        let hexes = extract_angle_hex_tokens(block);
        for pair in hexes.chunks_exact(2) {
            if let Ok(src) = u16::from_str_radix(pair[0], 16) {
                if let Some(dst) = decode_hex_utf16be(pair[1]) {
                    map.insert(src, dst);
                }
            }
        }
        rest = &rest[end + "endbfchar".len()..];
    }

    let mut rest = text.as_ref();
    while let Some(pos) = rest.find("beginbfrange") {
        rest = &rest[pos + "beginbfrange".len()..];
        let Some(end) = rest.find("endbfrange") else {
            break;
        };
        let block = &rest[..end];
        for line in block.lines() {
            let hexes = extract_angle_hex_tokens(line);
            if hexes.len() >= 3 {
                if let (Ok(start), Ok(stop), Ok(base)) = (
                    u16::from_str_radix(hexes[0], 16),
                    u16::from_str_radix(hexes[1], 16),
                    u32::from_str_radix(hexes[2], 16),
                ) {
                    if line.contains('[') {
                        for (offset, dst_hex) in hexes[2..].iter().enumerate() {
                            if let Some(dst) = decode_hex_utf16be(dst_hex) {
                                map.insert(start.wrapping_add(offset as u16), dst);
                            }
                        }
                    } else {
                        for code in start..=stop {
                            let uni = base + (code - start) as u32;
                            if let Some(ch) = char::from_u32(uni) {
                                map.insert(code, ch.to_string());
                            }
                        }
                    }
                }
            }
        }
        rest = &rest[end + "endbfrange".len()..];
    }

    (!map.is_empty()).then_some(map)
}

fn extract_angle_hex_tokens(input: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = input;
    while let Some(s) = rest.find('<') {
        rest = &rest[s + 1..];
        if let Some(e) = rest.find('>') {
            out.push(rest[..e].trim());
            rest = &rest[e + 1..];
        } else {
            break;
        }
    }
    out
}

fn decode_hex_utf16be(hex: &str) -> Option<String> {
    let mut units = Vec::new();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .filter_map(|i| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()))
        .collect();
    if bytes.len() == 1 {
        return Some((bytes[0] as char).to_string());
    }
    for pair in bytes.chunks_exact(2) {
        units.push(u16::from_be_bytes([pair[0], pair[1]]));
    }
    String::from_utf16(&units).ok()
}

fn obj_f32(obj: &Object) -> f32 {
    match obj {
        Object::Real(f) => *f,
        Object::Integer(i) => *i as f32,
        _ => 0.0,
    }
}

fn raw_glyph_key(bytes: &[u8]) -> String {
    let mut s = String::from("\u{E000}");
    for &b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02X}");
    }
    s
}

fn extract_pdf_string(
    obj: &Object,
    enc: Option<&lopdf::Encoding<'_>>,
    cmap: Option<&HashMap<u16, String>>,
) -> Option<String> {
    match obj {
        Object::String(bytes, _) => {
            if let Some(map) = cmap {
                if bytes.len() >= 2 && bytes.len() % 2 == 0 {
                    let mut out = String::new();
                    let mut matched_any = false;
                    for pair in bytes.chunks_exact(2) {
                        let cid = u16::from_be_bytes([pair[0], pair[1]]);
                        if let Some(s) = map.get(&cid) {
                            out.push_str(s);
                            matched_any = true;
                        }
                    }
                    if matched_any && !out.contains('\u{FFFD}') {
                        return Some(out);
                    }
                }
                let mut out = String::new();
                let mut matched_any = false;
                for &b in bytes {
                    if let Some(s) = map.get(&(b as u16)) {
                        out.push_str(s);
                        matched_any = true;
                    }
                }
                if matched_any && !out.contains('\u{FFFD}') {
                    return Some(out);
                }
                // CMap exists (CIDFont) but mapped to replacement char or missing entry -> preserve raw CID key
                if !bytes.is_empty() {
                    return Some(raw_glyph_key(bytes));
                }
            }
            if let Some(encoding) = enc {
                if let Ok(decoded) = Document::decode_text(encoding, bytes) {
                    if !decoded.contains('\u{FFFD}') {
                        return Some(decoded);
                    }
                }
            }
            if let Ok(s) = std::str::from_utf8(bytes) {
                if !s.contains('\u{FFFD}') {
                    return Some(s.to_string());
                }
            }
            if !bytes.is_empty() {
                Some(raw_glyph_key(bytes))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn mul_mat(a: [f32; 6], b: [f32; 6]) -> [f32; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn apply_mat(m: [f32; 6], x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}
