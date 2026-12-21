use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use consuo_core::{PaletteIndex, Project, StitchCell, ThreadCatalog, ThreadId};
use lopdf::content::Content;
use lopdf::{Document, Object};

#[derive(Debug, Clone)]
struct TextItem {
    x: f32,
    y: f32,
    font_name: String,
    text: String,
}

/// Imports a Pattern Keeper-compatible vector PDF chart (e.g., WinStitch / MacStitch / FlossCross).
///
/// Parses the legend pages (`Symbol | DMC Code | Name`) and calibrates each chart page's
/// 10x10 coordinate rulers to map every symbol glyph into its exact `(col, row)` stitch cell.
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

    let mut page_texts: Vec<Vec<TextItem>> = Vec::with_capacity(pages.len());
    for (&_page_num, &page_id) in &pages {
        let items = extract_page_text_items(&doc, page_id)?;
        page_texts.push(items);
    }

    // 1. Parse Legend pages to build (font_name, raw_symbol) -> ThreadId AND raw_symbol -> ThreadId
    let mut symbol_to_thread: HashMap<String, ThreadId> = HashMap::new();
    let mut legend_page_indices: Vec<usize> = Vec::new();
    let mut symbol_font_name: Option<String> = None;

    for (p_idx, items) in page_texts.iter().enumerate() {
        let mut found_on_page = 0usize;
        // Find all items containing "DMC" and look for the symbol item on the same row (within 4pt Y)
        for item in items {
            let tid_opt = parse_dmc_label(&item.text).or_else(|| {
                if item.text.trim().eq_ignore_ascii_case("DMC") {
                    // Look for the code token immediately to the right on the same Y row
                    let code_item = items
                        .iter()
                        .filter(|other| {
                            other.x > item.x + 2.0
                                && other.x < item.x + 80.0
                                && (other.y - item.y).abs() <= 4.5
                                && !other.text.trim().is_empty()
                        })
                        .min_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))?;
                    parse_dmc_label(&format!("DMC {}", code_item.text.trim()))
                } else {
                    None
                }
            });
            if let Some(tid) = tid_opt {
                // Find leftmost single-char/short token on the same Y band to the left of `item.x`
                let sym_candidate = items
                    .iter()
                    .filter(|other| {
                        other.x < item.x - 4.0
                            && (other.y - item.y).abs() <= 4.5
                            && !other.text.trim().is_empty()
                    })
                    .min_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));

                if let Some(sym) = sym_candidate {
                    let key = sym.text.trim().to_string();
                    if !key.is_empty() {
                        if symbol_font_name.is_none() && sym.font_name != item.font_name {
                            symbol_font_name = Some(sym.font_name.clone());
                        }
                        symbol_to_thread.insert(key, tid);
                        found_on_page += 1;
                    }
                }
            }
        }
        if found_on_page >= 2 {
            legend_page_indices.push(p_idx);
        }
    }

    if symbol_to_thread.is_empty() {
        let sample: Vec<String> = page_texts
            .last()
            .map(|items| {
                items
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

    let mut chart_pages: Vec<PageGrid> = Vec::new();
    for (p_idx, items) in page_texts.iter().enumerate() {
        if legend_page_indices.contains(&p_idx) {
            continue;
        }
        // Collect integer multiples of 10 (10..=1000) that are NOT in the symbol font
        let numeric_rulers: Vec<&TextItem> = items
            .iter()
            .filter(|it| {
                if let Some(ref sf) = symbol_font_name {
                    if &it.font_name == sf {
                        return false;
                    }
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

        // Top horizontal ruler: group sharing the highest Y (within 5pt)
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

        // Left vertical ruler: group sharing the lowest X (within 12pt) excluding top-row-only items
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
            chart_pages.push(PageGrid {
                page_idx: p_idx,
                x_rulers,
                y_rulers,
                ruler_top_y: max_y,
                ruler_left_x: min_x,
            });
        }
    }

    let cell_w = global_cell_w
        .or(global_cell_h)
        .ok_or_else(|| anyhow!("Could not calibrate grid cell width from PDF rulers"))?;
    let cell_h = global_cell_h.unwrap_or(cell_w);

    // 3. Extract all stitches across all calibrated chart pages
    let mut stitches: Vec<(u32, u32, ThreadId)> = Vec::new();
    let mut max_col = 0u32;
    let mut max_row = 0u32;

    for pg in &chart_pages {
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

        for item in &page_texts[pg.page_idx] {
            if let Some(ref sf) = symbol_font_name {
                if &item.font_name != sf {
                    continue;
                }
            } else if item.y >= pg.ruler_top_y - 2.0 || item.x <= pg.ruler_left_x + 2.0 {
                continue;
            }

            let trimmed = item.text.trim();
            let Some(tid) = symbol_to_thread.get(trimmed) else {
                continue;
            };

            let col_f = (item.x - grid_x0) / cell_w;
            let row_f = (grid_y0 - item.y) / cell_h;
            let col = col_f.floor() as i32;
            let row = row_f.floor() as i32;

            if col >= 0 && row >= 0 && col < 1000 && row < 1000 {
                let cx = col as u32;
                let cy = row as u32;
                max_col = max_col.max(cx + 1);
                max_row = max_row.max(cy + 1);
                stitches.push((cx, cy, tid.clone()));
            }
        }
    }

    if stitches.is_empty() {
        bail!("Found DMC legend ({} colors) but no stitch symbols matched on chart pages", symbol_to_thread.len());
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

fn parse_dmc_label(text: &str) -> Option<ThreadId> {
    let trimmed = text.trim();
    let rest = trimmed
        .strip_prefix("DMC")
        .or_else(|| trimmed.strip_prefix("dmc"))?
        .trim();
    if rest.is_empty() {
        return None;
    }
    // Take first whitespace-delimited token as the DMC code
    let raw_code = rest.split_whitespace().next()?;
    let normalized = normalize_dmc_code(raw_code);
    let catalog = ThreadCatalog::global();
    if let Some(color) = catalog.find_dmc_cotton(&normalized) {
        return Some(color.id.clone());
    }
    // Try case-insensitive search across all DMC lines
    let lower = normalized.to_lowercase();
    if let Some(color) = catalog.all().iter().find(|c| c.id.code.to_lowercase() == lower) {
        return Some(color.id.clone());
    }
    Some(ThreadId::dmc(normalized))
}

fn normalize_dmc_code(raw: &str) -> String {
    let trimmed = raw.trim();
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
        // Strip leading zeros (e.g. "09" -> "9", "01" -> "1")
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

fn extract_page_text_items(doc: &Document, page_id: lopdf::ObjectId) -> Result<Vec<TextItem>> {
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
                    items.push(TextItem {
                        x: wx,
                        y: wy,
                        font_name: resolved_font,
                        text,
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
                                // Large negative kerning separates distinct ruler labels / columns
                                if kern < -400.0 && !chunk.is_empty() {
                                    let (wx, wy) = apply_mat(ctm, chunk_start_x, ty);
                                    items.push(TextItem {
                                        x: wx,
                                        y: wy,
                                        font_name: resolved_font.clone(),
                                        text: std::mem::take(&mut chunk),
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
                                    cur_x += s.chars().count() as f32 * cur_font_size * 0.55 * tm_scale_x;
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
                        });
                    }
                }
            }
            _ => {}
        }
    }

    Ok(items)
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
    let bytes = stream.decompressed_content().unwrap_or_else(|_| stream.content.clone());
    let text = String::from_utf8_lossy(&bytes);
    let mut map = HashMap::new();

    // Parse beginbfchar ... endbfchar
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

    // Parse beginbfrange ... endbfrange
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

fn extract_pdf_string(
    obj: &Object,
    enc: Option<&lopdf::Encoding<'_>>,
    cmap: Option<&HashMap<u16, String>>,
) -> Option<String> {
    match obj {
        Object::String(bytes, _) => {
            if let Some(map) = cmap {
                // Try 2-byte big-endian CIDs first (Identity-H), then 1-byte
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
                    if matched_any {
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
                if matched_any {
                    return Some(out);
                }
            }
            if let Some(encoding) = enc {
                if let Ok(decoded) = Document::decode_text(encoding, bytes) {
                    return Some(decoded);
                }
            }
            if let Ok(s) = std::str::from_utf8(bytes) {
                Some(s.to_string())
            } else {
                Some(bytes.iter().map(|&b| b as char).collect())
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
