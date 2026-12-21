use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use consuo_core::{Project, ProjectEstimate, StitchCell};
use krilla::color::rgb::Color as PdfRgb;
use krilla::font::Font;
use krilla::geom::{Point, Rect};
use krilla::path::{Fill, PathBuilder, Stroke};
use krilla::{Document, PageSettings};

#[derive(Debug, Clone)]
pub struct PdfExportOptions {
    pub color_blocks: bool,
    pub cells_per_page_x: u32,
    pub cells_per_page_y: u32,
    pub overlap_cells: u32,
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            color_blocks: true,
            cells_per_page_x: 50,
            cells_per_page_y: 65,
            overlap_cells: 3,
        }
    }
}

pub fn export_pdf(project: &Project, path: &Path, options: &PdfExportOptions) -> Result<()> {
    let bytes = export_pdf_bytes(project, options)?;
    fs::write(path, bytes).with_context(|| format!("failed to write PDF {}", path.display()))?;
    Ok(())
}

pub fn export_pdf_bytes(project: &Project, options: &PdfExportOptions) -> Result<Vec<u8>> {
    // A4 portrait in points (210mm x 297mm)
    let page_w: f32 = 595.28;
    let page_h: f32 = 841.89;
    let margin: f32 = 40.0;

    let font = load_system_font();
    let symbol_font = load_symbol_font().or_else(|| font.clone());
    let est = ProjectEstimate::compute(project);
    let composite = project.composite_grid();
    let backstitches = project.visible_backstitches();

    let mut document = Document::new();

    // =========================================================================
    // PAGE 1: Cover, Dimensions, Color Preview, and Color Key Legend
    // =========================================================================
    {
        let mut page = document.start_page_with(PageSettings::new(page_w, page_h));
        let mut surface = page.surface();

        let mut y = margin + 16.0;
        draw_text_if_font(&mut surface, &font, margin, y, 18.0, &project.title, PdfRgb::new(25, 25, 30));
        y += 18.0;

        let subtitle = format!(
            "{}×{} stitches • {}ct (over {}) • Finished: {:.1}×{:.1} cm ({:.1}×{:.1} in) • Cut: {:.1}×{:.1} cm • Total: {} stitches",
            project.width,
            project.height,
            project.fabric.count,
            project.fabric.over_threads,
            est.fabric.finished_width_cm,
            est.fabric.finished_height_cm,
            est.fabric.finished_width_in,
            est.fabric.finished_height_in,
            est.fabric.cut_width_cm,
            est.fabric.cut_height_cm,
            est.total_full_stitches,
        );
        draw_text_if_font(&mut surface, &font, margin, y, 8.5, &subtitle, PdfRgb::new(90, 90, 100));
        y += 18.0;

        // Pattern preview box (max 220pt tall)
        let max_prev_w = page_w - margin * 2.0;
        let max_prev_h = 210.0;
        let cell_pt = (max_prev_w / project.width.max(1) as f32)
            .min(max_prev_h / project.height.max(1) as f32)
            .min(10.0);
        let prev_w = project.width as f32 * cell_pt;
        let prev_h = project.height as f32 * cell_pt;
        let prev_x = margin + (max_prev_w - prev_w) * 0.5;
        let prev_y = y;

        // Fabric background
        fill_rect(
            &mut surface,
            prev_x,
            prev_y,
            prev_w,
            prev_h,
            rgb_pdf(project.fabric.color_rgb),
        );
        stroke_rect(&mut surface, prev_x, prev_y, prev_w, prev_h, 0.75, PdfRgb::new(160, 160, 165));

        for gy in 0..project.height {
            for gx in 0..project.width {
                if let StitchCell::Full(pal) = composite[(gy * project.width + gx) as usize] {
                    if let Some(entry) = project.palette.get(pal as usize) {
                        fill_rect(
                            &mut surface,
                            prev_x + gx as f32 * cell_pt,
                            prev_y + gy as f32 * cell_pt,
                            cell_pt,
                            cell_pt,
                            rgb_pdf(entry.rgb),
                        );
                    }
                }
            }
        }
        for bs in &backstitches {
            if let Some(entry) = project.palette.get(bs.palette_index as usize) {
                let x1 = prev_x + (bs.start.x as f32 * 0.5) * cell_pt;
                let y1 = prev_y + (bs.start.y as f32 * 0.5) * cell_pt;
                let x2 = prev_x + (bs.end.x as f32 * 0.5) * cell_pt;
                let y2 = prev_y + (bs.end.y as f32 * 0.5) * cell_pt;
                stroke_line(&mut surface, x1, y1, x2, y2, (cell_pt * 0.18).max(0.5), rgb_pdf(entry.rgb));
            }
        }

        y = prev_y + prev_h + 24.0;
        draw_text_if_font(&mut surface, &font, margin, y, 12.0, "Color Key & Floss Estimate", PdfRgb::new(25, 25, 30));
        y += 14.0;

        // Legend header
        draw_legend_header(&mut surface, &font, margin, page_w, &mut y);

        let mut next_legend_idx = project.palette.len();
        for (idx, entry) in project.palette.iter().enumerate() {
            if y > page_h - margin - 14.0 {
                next_legend_idx = idx;
                break;
            }
            draw_legend_row(
                &mut surface,
                &font,
                &symbol_font,
                margin,
                y,
                entry,
                est.per_color.get(idx),
            );
            y += 15.0;
        }

        surface.finish();
        page.finish();

        // Continuation legend pages when palette has many colors (e.g., 30-100+ colors)
        while next_legend_idx < project.palette.len() {
            let mut page = document.start_page_with(PageSettings::new(page_w, page_h));
            let mut surface = page.surface();
            let mut cy = margin + 14.0;
            draw_text_if_font(
                &mut surface,
                &font,
                margin,
                cy,
                12.0,
                &format!("{} — Color Key (continued)", project.title),
                PdfRgb::new(25, 25, 30),
            );
            cy += 16.0;
            draw_legend_header(&mut surface, &font, margin, page_w, &mut cy);

            let mut idx = next_legend_idx;
            while idx < project.palette.len() && cy <= page_h - margin - 14.0 {
                let entry = &project.palette[idx];
                draw_legend_row(
                    &mut surface,
                    &font,
                    &symbol_font,
                    margin,
                    cy,
                    entry,
                    est.per_color.get(idx),
                );
                cy += 15.0;
                idx += 1;
            }
            next_legend_idx = idx;
            surface.finish();
            page.finish();
        }
    }

    // =========================================================================
    // PATTERN PAGES: Multi-page tiled grid with 10x10 major lines & overlap
    // =========================================================================
    let tile_w = options.cells_per_page_x.max(10);
    let tile_h = options.cells_per_page_y.max(10);
    let overlap = options.overlap_cells.min(5);

    let pages_x = project.width.div_ceil(tile_w).max(1);
    let pages_y = project.height.div_ceil(tile_h).max(1);
    let total_chart_pages = pages_x * pages_y;

    let avail_w = page_w - margin * 2.0 - 18.0;
    let avail_h = page_h - margin * 2.0 - 40.0;

    let mut page_num = 0;
    for py in 0..pages_y {
        for px in 0..pages_x {
            page_num += 1;
            let start_x = px * tile_w;
            let start_y = py * tile_h;
            let end_x = (start_x + tile_w + if px + 1 < pages_x { overlap } else { 0 }).min(project.width);
            let end_y = (start_y + tile_h + if py + 1 < pages_y { overlap } else { 0 }).min(project.height);
            let cols = (end_x - start_x).max(1);
            let rows = (end_y - start_y).max(1);

            let cell_pt = (avail_w / cols as f32).min(avail_h / rows as f32).min(14.0);
            let grid_x = margin + 18.0;
            let grid_y = margin + 32.0;
            let grid_w = cols as f32 * cell_pt;
            let grid_h = rows as f32 * cell_pt;

            let mut page = document.start_page_with(PageSettings::new(page_w, page_h));
            let mut surface = page.surface();

            let header = format!(
                "{} — Chart Page {page_num} of {total_chart_pages} (Row {}, Col {} • X {}..{}, Y {}..{})",
                project.title,
                py + 1,
                px + 1,
                start_x + 1,
                end_x,
                start_y + 1,
                end_y
            );
            draw_text_if_font(&mut surface, &font, margin, margin + 10.0, 9.0, &header, PdfRgb::new(40, 40, 45));

            // Shade overlap strips on right/bottom edges
            if px + 1 < pages_x && end_x > start_x + tile_w {
                let ov_x = grid_x + tile_w as f32 * cell_pt;
                let ov_w = (end_x - (start_x + tile_w)) as f32 * cell_pt;
                fill_rect(&mut surface, ov_x, grid_y, ov_w, grid_h, PdfRgb::new(238, 238, 242));
            }
            if py + 1 < pages_y && end_y > start_y + tile_h {
                let ov_y = grid_y + tile_h as f32 * cell_pt;
                let ov_h = (end_y - (start_y + tile_h)) as f32 * cell_pt;
                fill_rect(&mut surface, grid_x, ov_y, grid_w, ov_h, PdfRgb::new(238, 238, 242));
            }

            // Stitch cells
            for gy in start_y..end_y {
                for gx in start_x..end_x {
                    let StitchCell::Full(pal) = composite[(gy * project.width + gx) as usize] else {
                        continue;
                    };
                    let Some(entry) = project.palette.get(pal as usize) else {
                        continue;
                    };
                    let cx = grid_x + (gx - start_x) as f32 * cell_pt;
                    let cy = grid_y + (gy - start_y) as f32 * cell_pt;

                    if options.color_blocks {
                        fill_rect(&mut surface, cx, cy, cell_pt, cell_pt, rgb_pdf(entry.rgb));
                    }

                    let sym_col = if options.color_blocks {
                        let lum = 0.299 * entry.rgb[0] as f32
                            + 0.587 * entry.rgb[1] as f32
                            + 0.114 * entry.rgb[2] as f32;
                        if lum > 140.0 {
                            PdfRgb::new(20, 20, 24)
                        } else {
                            PdfRgb::new(250, 250, 252)
                        }
                    } else {
                        PdfRgb::new(20, 20, 24)
                    };

                    draw_symbol_if_font(
                        &mut surface,
                        &font,
                        &symbol_font,
                        cx + cell_pt * 0.22,
                        cy + cell_pt * 0.78,
                        (cell_pt * 0.70).clamp(4.0, 10.5),
                        entry.symbol,
                        sym_col,
                    );
                }
            }

            // Grid lines (1x1 minor + 10x10 bold major) & 10x10 coordinate rulers
            for dx in 0..=cols {
                let gx = start_x + dx;
                let x_pt = grid_x + dx as f32 * cell_pt;
                let is_major = gx % 10 == 0 || dx == 0 || dx == cols;
                let sw = if is_major { 0.9 } else { 0.3 };
                let col = if is_major {
                    PdfRgb::new(40, 40, 48)
                } else {
                    PdfRgb::new(170, 170, 178)
                };
                stroke_line(&mut surface, x_pt, grid_y, x_pt, grid_y + grid_h, sw, col);
                if gx > 0 && gx % 10 == 0 {
                    draw_text_if_font(
                        &mut surface,
                        &font,
                        x_pt - 5.0,
                        grid_y - 4.0,
                        6.5,
                        &gx.to_string(),
                        PdfRgb::new(60, 60, 68),
                    );
                }
            }
            for dy in 0..=rows {
                let gy = start_y + dy;
                let y_pt = grid_y + dy as f32 * cell_pt;
                let is_major = gy % 10 == 0 || dy == 0 || dy == rows;
                let sw = if is_major { 0.9 } else { 0.3 };
                let col = if is_major {
                    PdfRgb::new(40, 40, 48)
                } else {
                    PdfRgb::new(170, 170, 178)
                };
                stroke_line(&mut surface, grid_x, y_pt, grid_x + grid_w, y_pt, sw, col);
                if gy > 0 && gy % 10 == 0 {
                    draw_text_if_font(
                        &mut surface,
                        &font,
                        margin,
                        y_pt + 2.5,
                        6.5,
                        &gy.to_string(),
                        PdfRgb::new(60, 60, 68),
                    );
                }
            }

            // Backstitches intersecting this tile
            for bs in &backstitches {
                let bx1 = bs.start.x as f32 * 0.5;
                let by1 = bs.start.y as f32 * 0.5;
                let bx2 = bs.end.x as f32 * 0.5;
                let by2 = bs.end.y as f32 * 0.5;
                let sx = start_x as f32;
                let sy = start_y as f32;
                let ex = end_x as f32;
                let ey = end_y as f32;
                if (bx1 >= sx && bx1 <= ex && by1 >= sy && by1 <= ey)
                    || (bx2 >= sx && bx2 <= ex && by2 >= sy && by2 <= ey)
                {
                    if let Some(entry) = project.palette.get(bs.palette_index as usize) {
                        let x1 = grid_x + (bx1 - sx) * cell_pt;
                        let y1 = grid_y + (by1 - sy) * cell_pt;
                        let x2 = grid_x + (bx2 - sx) * cell_pt;
                        let y2 = grid_y + (by2 - sy) * cell_pt;
                        stroke_line(
                            &mut surface,
                            x1,
                            y1,
                            x2,
                            y2,
                            (cell_pt * 0.16).max(0.8),
                            rgb_pdf(entry.rgb),
                        );
                    }
                }
            }

            surface.finish();
            page.finish();
        }
    }

    document
        .finish()
        .map_err(|e| anyhow!("failed to finalize PDF document: {e:?}"))
}

fn load_system_font() -> Option<Font> {
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\calibri.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            if let Some(font) = Font::new(Arc::new(bytes), 0, vec![]) {
                return Some(font);
            }
        }
    }
    None
}

fn load_symbol_font() -> Option<Font> {
    let candidates = [
        r"C:\Windows\Fonts\seguisym.ttf",
        r"C:\Windows\Fonts\arialuni.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/System/Library/Fonts/Apple Symbols.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            if let Some(font) = Font::new(Arc::new(bytes), 0, vec![]) {
                return Some(font);
            }
        }
    }
    None
}

fn draw_legend_header(
    surface: &mut krilla::surface::Surface<'_>,
    font: &Option<Font>,
    margin: f32,
    page_w: f32,
    y: &mut f32,
) {
    draw_text_if_font(surface, font, margin + 22.0, *y, 8.0, "Sym", PdfRgb::new(90, 90, 100));
    draw_text_if_font(surface, font, margin + 52.0, *y, 8.0, "Thread", PdfRgb::new(90, 90, 100));
    draw_text_if_font(surface, font, margin + 150.0, *y, 8.0, "Name", PdfRgb::new(90, 90, 100));
    draw_text_if_font(surface, font, margin + 335.0, *y, 8.0, "Stitches", PdfRgb::new(90, 90, 100));
    draw_text_if_font(surface, font, margin + 395.0, *y, 8.0, "Strands", PdfRgb::new(90, 90, 100));
    draw_text_if_font(surface, font, margin + 455.0, *y, 8.0, "Skeins", PdfRgb::new(90, 90, 100));
    *y += 5.0;
    stroke_line(surface, margin, *y, page_w - margin, *y, 0.75, PdfRgb::new(180, 180, 185));
    *y += 12.0;
}

fn draw_legend_row(
    surface: &mut krilla::surface::Surface<'_>,
    font: &Option<Font>,
    symbol_font: &Option<Font>,
    margin: f32,
    y: f32,
    entry: &consuo_core::PaletteEntry,
    c_est: Option<&consuo_core::ColorEstimate>,
) {
    let st_count = c_est.map_or(0, |c| c.full_stitches);
    let skeins = c_est.map_or(0, |c| c.skeins_needed);

    fill_rect(surface, margin, y - 9.0, 12.0, 10.0, rgb_pdf(entry.rgb));
    stroke_rect(surface, margin, y - 9.0, 12.0, 10.0, 0.4, PdfRgb::new(50, 50, 55));

    draw_symbol_if_font(
        surface,
        font,
        symbol_font,
        margin + 24.0,
        y,
        9.0,
        entry.symbol,
        PdfRgb::new(20, 20, 24),
    );
    draw_text_if_font(surface, font, margin + 52.0, y, 8.5, &format!("{}", entry.thread_id), PdfRgb::new(20, 20, 24));
    draw_text_if_font(surface, font, margin + 150.0, y, 8.5, &entry.name, PdfRgb::new(40, 40, 45));
    draw_text_if_font(surface, font, margin + 335.0, y, 8.5, &st_count.to_string(), PdfRgb::new(40, 40, 45));
    draw_text_if_font(surface, font, margin + 395.0, y, 8.5, &format!("{} / {}", entry.full_strands, entry.backstitch_strands), PdfRgb::new(40, 40, 45));
    draw_text_if_font(surface, font, margin + 455.0, y, 8.5, &skeins.to_string(), PdfRgb::new(20, 20, 24));
}

fn draw_symbol_if_font(
    surface: &mut krilla::surface::Surface<'_>,
    text_font: &Option<Font>,
    symbol_font: &Option<Font>,
    x: f32,
    y: f32,
    size: f32,
    symbol: char,
    color: PdfRgb,
) {
    let chosen = if symbol.is_ascii() {
        text_font.as_ref().or(symbol_font.as_ref())
    } else {
        symbol_font.as_ref().or(text_font.as_ref())
    };
    if let Some(f) = chosen {
        let mut buf = [0u8; 4];
        let s = symbol.encode_utf8(&mut buf);
        let fill = Fill {
            paint: color.into(),
            ..Default::default()
        };
        surface.fill_text(
            Point::from_xy(x, y),
            fill,
            f.clone(),
            size,
            &[],
            s,
            false,
            None,
        );
    }
}

fn draw_text_if_font(
    surface: &mut krilla::surface::Surface<'_>,
    font: &Option<Font>,
    x: f32,
    y: f32,
    size: f32,
    text: &str,
    color: PdfRgb,
) {
    if let Some(f) = font {
        let fill = Fill {
            paint: color.into(),
            ..Default::default()
        };
        surface.fill_text(
            Point::from_xy(x, y),
            fill,
            f.clone(),
            size,
            &[],
            text,
            false,
            None,
        );
    }
}

fn rgb_pdf(c: [u8; 3]) -> PdfRgb {
    PdfRgb::new(c[0], c[1], c[2])
}

fn fill_rect(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: PdfRgb,
) {
    if let Some(rect) = Rect::from_xywh(x, y, w.max(0.01), h.max(0.01)) {
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        if let Some(path) = pb.finish() {
            surface.fill_path(
                &path,
                Fill {
                    paint: color.into(),
                    ..Default::default()
                },
            );
        }
    }
}

fn stroke_rect(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    width: f32,
    color: PdfRgb,
) {
    if let Some(rect) = Rect::from_xywh(x, y, w.max(0.01), h.max(0.01)) {
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        if let Some(path) = pb.finish() {
            let _ = surface.stroke_path(
                &path,
                Stroke {
                    paint: color.into(),
                    width,
                    ..Default::default()
                },
            );
        }
    }
}

fn stroke_line(
    surface: &mut krilla::surface::Surface<'_>,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    width: f32,
    color: PdfRgb,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    if let Some(path) = pb.finish() {
        let _ = surface.stroke_path(
            &path,
            Stroke {
                paint: color.into(),
                width,
                ..Default::default()
            },
        );
    }
}
