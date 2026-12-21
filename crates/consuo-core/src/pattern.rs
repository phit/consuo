use std::collections::{HashSet, VecDeque};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::progress::StitchProgress;
use crate::thread::{ThreadCatalog, ThreadId};

pub type PaletteIndex = u16;

/// Curated set of high-legibility geometric & pictographic symbols for cross-stitch charts.
/// All glyphs are supported by Segoe UI Symbol / DejaVu Sans and avoid letters or ambiguous pairs.
pub const CHART_SYMBOLS: &[char] = &[
    // Core geometric (filled & hollow)
    '●', '▲', '■', '◆', '★', '✚', '✖', '✦', '◉', '▼', '◀', '▶', '◇', '○', '△', '□',
    '▽', '◁', '▷', '◈', '◎', '◐', '◑', '◒', '◓', '◩', '◪', '◫', '▪', '▫', '▬', '▭',
    // Quarters, hexagons, ovals & diamonds
    '◰', '◱', '◲', '◳', '◴', '◵', '◶', '◷', '⬢', '⬡', '⬟', '⬠', '⬭', '⬮', '❖', '❍',
    // Stars, crosses & florets
    '☆', '✧', '✪', '✱', '✳', '✴', '✶', '✹', '✺', '✻', '✽', '✿', '❀', '❁', '❂', '❄',
    '❅', '❇', '✢', '✣', '✤', '✥', '✙', '✛', '✜', '✝', '✠', '✡', '✕', '✗', '❏', '❑',
    // Card suits, music, weather & celestial
    '♠', '♣', '♥', '♦', '♤', '♧', '♡', '♢', '♪', '♫', '☀', '☁', '☂', '☃', '☾', '⚡',
    // Arrows
    '↑', '↓', '←', '→', '↖', '↗', '↘', '↙', '↔', '↕', '⇐', '⇒', '⇑', '⇓', '⇔', '⇕',
    // Math & boxed/circled operators
    '⊕', '⊖', '⊗', '⊘', '⊙', '⊚', '⊞', '⊟', '⊠', '⊡', '∞', '≠', '≤', '≥', '∑', '÷',
    '±', '§', '£', '¥', '€', '©', '®', '¶', '†', '‡', 'Ω', 'Δ', 'Φ', 'Ψ', 'λ', 'μ',
    // Punctuation & fallback marks
    '@', '#', '$', '%', '&', '?', '=', '+', '-', '/', '\\', '^', '~', '*', '!', ':',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StitchCell {
    Empty,
    Full(PaletteIndex),
}

impl StitchCell {
    pub fn is_empty(self) -> bool {
        matches!(self, StitchCell::Empty)
    }

    pub fn palette_index(self) -> Option<PaletteIndex> {
        match self {
            StitchCell::Empty => None,
            StitchCell::Full(idx) => Some(idx),
        }
    }
}

/// Grid coordinates in half-cell units (2 units = 1 stitch cell).
/// Even coordinates lie on cell corners; odd coordinates lie on edge midpoints or cell centers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct HalfGridPoint {
    pub x: u32,
    pub y: u32,
}

impl HalfGridPoint {
    pub fn new(x: u32, y: u32) -> Self {
        Self { x, y }
    }

    pub fn from_cell_corner(cx: u32, cy: u32) -> Self {
        Self {
            x: cx * 2,
            y: cy * 2,
        }
    }

    /// Euclidean length in stitch-cell units.
    pub fn distance_in_cells(self, other: Self) -> f32 {
        let dx = (self.x as f32 - other.x as f32) * 0.5;
        let dy = (self.y as f32 - other.y as f32) * 0.5;
        (dx * dx + dy * dy).sqrt()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backstitch {
    pub id: Uuid,
    pub start: HalfGridPoint,
    pub end: HalfGridPoint,
    pub palette_index: PaletteIndex,
    pub strands: u8,
}

impl Backstitch {
    pub fn new(start: HalfGridPoint, end: HalfGridPoint, palette_index: PaletteIndex, strands: u8) -> Self {
        // Canonicalize direction so duplicate-segment detection is order-independent.
        let (start, end) = if start <= end { (start, end) } else { (end, start) };
        Self {
            id: Uuid::new_v4(),
            start,
            end,
            palette_index,
            strands: strands.max(1),
        }
    }

    pub fn length_in_cells(&self) -> f32 {
        self.start.distance_in_cells(self.end)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaletteEntry {
    pub thread_id: ThreadId,
    pub name: String,
    pub rgb: [u8; 3],
    pub symbol: char,
    pub full_strands: u8,
    pub backstitch_strands: u8,
}

impl PaletteEntry {
    pub fn from_thread_id(thread_id: ThreadId, symbol: char) -> Self {
        let catalog = ThreadCatalog::global();
        if let Some(color) = catalog.get(&thread_id) {
            Self {
                thread_id,
                name: color.name.clone(),
                rgb: color.rgb,
                symbol,
                full_strands: 2,
                backstitch_strands: 1,
            }
        } else {
            Self {
                name: thread_id.code.clone(),
                thread_id,
                rgb: [128, 128, 128],
                symbol,
                full_strands: 2,
                backstitch_strands: 1,
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricSpec {
    pub count: u8,
    pub over_threads: u8,
    pub color_rgb: [u8; 3],
    pub margin_inches: f32,
}

impl Default for FabricSpec {
    fn default() -> Self {
        Self {
            count: 14,
            over_threads: 1,
            color_rgb: [248, 245, 238], // Warm off-white Aida
            margin_inches: 3.0,
        }
    }
}

impl FabricSpec {
    /// Stitches per inch (e.g., 14ct over 1 = 14.0, 28ct over 2 = 14.0).
    pub fn stitches_per_inch(&self) -> f32 {
        (self.count as f32) / (self.over_threads.max(1) as f32)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternLayer {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub group: Option<String>,
    pub visible: bool,
    pub locked: bool,
    pub opacity: f32,
    pub cells: Vec<StitchCell>,
    pub backstitches: Vec<Backstitch>,
}

impl PatternLayer {
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            group: None,
            visible: true,
            locked: false,
            opacity: 1.0,
            cells: vec![StitchCell::Empty; (width * height) as usize],
            backstitches: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SymmetryMode {
    #[default]
    None,
    Horizontal,
    Vertical,
    Quad,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceImage {
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub scale: f32,
    pub above_stitches: bool,
    /// PNG bytes stored as base64 so projects remain self-contained in `.consuo.svg`.
    pub png_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub format_version: u32,
    pub id: Uuid,
    pub title: String,
    pub author: String,
    pub notes: String,
    pub width: u32,
    pub height: u32,
    pub fabric: FabricSpec,
    pub palette: Vec<PaletteEntry>,
    pub layers: Vec<PatternLayer>,
    pub active_layer: usize,
    #[serde(default)]
    pub reference_image: Option<ReferenceImage>,
    pub progress: StitchProgress,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Project {
    pub const CURRENT_FORMAT_VERSION: u32 = 1;

    pub fn new(title: impl Into<String>, width: u32, height: u32) -> Self {
        let now = Utc::now();
        let width = width.max(1);
        let height = height.max(1);
        let base_layer = PatternLayer::new("Layer 1", width, height);
        Self {
            format_version: Self::CURRENT_FORMAT_VERSION,
            id: Uuid::new_v4(),
            title: title.into(),
            author: String::new(),
            notes: String::new(),
            width,
            height,
            fabric: FabricSpec::default(),
            palette: Vec::new(),
            layers: vec![base_layer],
            active_layer: 0,
            reference_image: None,
            progress: StitchProgress::new(width, height),
            created_at: now,
            updated_at: now,
        }
    }

    #[inline]
    pub fn in_bounds(&self, x: u32, y: u32) -> bool {
        x < self.width && y < self.height
    }

    #[inline]
    pub fn cell_index(&self, x: u32, y: u32) -> usize {
        (y * self.width + x) as usize
    }

    /// Ensures a ThreadId is in the project palette, returning its PaletteIndex.
    pub fn ensure_palette_thread(&mut self, thread_id: ThreadId) -> PaletteIndex {
        if let Some(idx) = self.palette.iter().position(|e| e.thread_id == thread_id) {
            return idx as PaletteIndex;
        }
        let symbol = self.next_available_symbol();
        let entry = PaletteEntry::from_thread_id(thread_id, symbol);
        let idx = self.palette.len() as PaletteIndex;
        self.palette.push(entry);
        self.updated_at = Utc::now();
        idx
    }

    /// Replaces `palette[index]` with `new_thread_id`.
    /// - If `new_thread_id` is not yet in the palette, swaps it in place (preserving symbol).
    /// - If `new_thread_id` is already in the palette at `existing`, merges all stitches,
    ///   backstitches, and parked threads from `index` into `existing` and removes `index`.
    /// Returns the resulting `PaletteIndex` of `new_thread_id`.
    pub fn replace_palette_thread(
        &mut self,
        index: PaletteIndex,
        new_thread_id: ThreadId,
    ) -> Option<PaletteIndex> {
        let idx = index as usize;
        if idx >= self.palette.len() {
            return None;
        }
        if self.palette[idx].thread_id == new_thread_id {
            return Some(index);
        }

        if let Some(existing_usize) = self
            .palette
            .iter()
            .position(|e| e.thread_id == new_thread_id)
        {
            let existing = existing_usize as PaletteIndex;
            // Remap all references from `index` -> `existing`
            for layer in &mut self.layers {
                for cell in &mut layer.cells {
                    if *cell == StitchCell::Full(index) {
                        *cell = StitchCell::Full(existing);
                    }
                }
                for bs in &mut layer.backstitches {
                    if bs.palette_index == index {
                        bs.palette_index = existing;
                    }
                }
            }
            for pt in &mut self.progress.parked_threads {
                if pt.palette_index == index {
                    pt.palette_index = existing;
                }
            }
            // Now remove the now-unused `index` and shift higher indices down by 1
            self.remove_palette_color(index);
            let final_idx = if existing > index {
                existing - 1
            } else {
                existing
            };
            Some(final_idx)
        } else {
            let symbol = self.palette[idx].symbol;
            let full_strands = self.palette[idx].full_strands;
            let bs_strands = self.palette[idx].backstitch_strands;
            let mut replacement = PaletteEntry::from_thread_id(new_thread_id, symbol);
            replacement.full_strands = full_strands;
            replacement.backstitch_strands = bs_strands;
            self.palette[idx] = replacement;
            self.updated_at = Utc::now();
            Some(index)
        }
    }

    /// Removes `index` from `palette`, clearing any stitches/backstitches using it
    /// and shifting all higher `PaletteIndex` references down by 1.
    pub fn remove_palette_color(&mut self, index: PaletteIndex) -> bool {
        let idx = index as usize;
        if idx >= self.palette.len() {
            return false;
        }
        self.palette.remove(idx);

        for layer in &mut self.layers {
            for cell in &mut layer.cells {
                if let StitchCell::Full(p) = *cell {
                    if p == index {
                        *cell = StitchCell::Empty;
                    } else if p > index {
                        *cell = StitchCell::Full(p - 1);
                    }
                }
            }
            layer.backstitches.retain_mut(|bs| {
                if bs.palette_index == index {
                    false
                } else {
                    if bs.palette_index > index {
                        bs.palette_index -= 1;
                    }
                    true
                }
            });
        }

        self.progress.parked_threads.retain_mut(|pt| {
            if pt.palette_index == index {
                false
            } else {
                if pt.palette_index > index {
                    pt.palette_index -= 1;
                }
                true
            }
        });

        self.updated_at = Utc::now();
        true
    }

    /// Removes all palette colors that have zero stitches and zero backstitches across all layers.
    pub fn remove_unused_palette_colors(&mut self) -> usize {
        let mut used = vec![false; self.palette.len()];
        for layer in &self.layers {
            for &cell in &layer.cells {
                if let StitchCell::Full(p) = cell {
                    if let Some(slot) = used.get_mut(p as usize) {
                        *slot = true;
                    }
                }
            }
            for bs in &layer.backstitches {
                if let Some(slot) = used.get_mut(bs.palette_index as usize) {
                    *slot = true;
                }
            }
        }
        let mut removed = 0;
        for idx in (0..used.len()).rev() {
            if !used[idx] && self.remove_palette_color(idx as PaletteIndex) {
                removed += 1;
            }
        }
        removed
    }

    pub fn next_available_symbol(&self) -> char {
        let used: HashSet<char> = self.palette.iter().map(|e| e.symbol).collect();
        for &ch in CHART_SYMBOLS {
            if !used.contains(&ch) {
                return ch;
            }
        }
        '•'
    }

    /// Composites the top-most visible non-empty stitch at `(x, y)`.
    /// Layers are ordered bottom-to-top (`layers.last()` is top-most).
    pub fn composite_cell(&self, x: u32, y: u32) -> StitchCell {
        if !self.in_bounds(x, y) {
            return StitchCell::Empty;
        }
        let idx = self.cell_index(x, y);
        for layer in self.layers.iter().rev() {
            if !layer.visible {
                continue;
            }
            if let Some(&cell) = layer.cells.get(idx) {
                if !cell.is_empty() {
                    return cell;
                }
            }
        }
        StitchCell::Empty
    }

    /// Returns a flattened grid of composited cells with their layer opacity (row-major).
    /// Computed once per edit so 120 FPS canvas rendering does O(1) lookups per cell.
    pub fn composite_grid_with_opacity(&self) -> Vec<Option<(PaletteIndex, f32)>> {
        let total = (self.width * self.height) as usize;
        let mut out = vec![None; total];
        for layer in &self.layers {
            if !layer.visible || layer.opacity <= 0.0 {
                continue;
            }
            let op = layer.opacity.clamp(0.0, 1.0);
            for (dst, &src) in out.iter_mut().zip(layer.cells.iter()) {
                if let StitchCell::Full(pal) = src {
                    *dst = Some((pal, op));
                }
            }
        }
        out
    }

    /// Returns a flattened grid of composited cells (row-major).
    pub fn composite_grid(&self) -> Vec<StitchCell> {
        let total = (self.width * self.height) as usize;
        let mut out = vec![StitchCell::Empty; total];
        for layer in &self.layers {
            if !layer.visible {
                continue;
            }
            for (dst, &src) in out.iter_mut().zip(layer.cells.iter()) {
                if !src.is_empty() {
                    *dst = src;
                }
            }
        }
        out
    }

    /// Returns all visible backstitches across visible layers.
    pub fn visible_backstitches(&self) -> Vec<&Backstitch> {
        let mut out = Vec::new();
        for layer in &self.layers {
            if layer.visible {
                out.extend(layer.backstitches.iter());
            }
        }
        out
    }

    /// Composites the top-most visible non-empty stitch at `(x, y)` along with its layer opacity.
    pub fn composite_cell_with_opacity(&self, x: u32, y: u32) -> Option<(PaletteIndex, f32)> {
        if !self.in_bounds(x, y) {
            return None;
        }
        let idx = self.cell_index(x, y);
        for layer in self.layers.iter().rev() {
            if !layer.visible || layer.opacity <= 0.0 {
                continue;
            }
            if let Some(&StitchCell::Full(pal)) = layer.cells.get(idx) {
                return Some((pal, layer.opacity.clamp(0.0, 1.0)));
            }
        }
        None
    }

    /// Resizes the pattern canvas non-destructively, preserving existing stitches
    /// and progress within the overlapping top-left `(0..min_w, 0..min_h)` region.
    pub fn resize_canvas(&mut self, new_width: u32, new_height: u32) {
        let new_width = new_width.clamp(4, 500);
        let new_height = new_height.clamp(4, 500);
        if new_width == self.width && new_height == self.height {
            return;
        }
        let copy_w = self.width.min(new_width);
        let copy_h = self.height.min(new_height);

        for layer in &mut self.layers {
            let mut next_cells = vec![StitchCell::Empty; (new_width * new_height) as usize];
            for y in 0..copy_h {
                for x in 0..copy_w {
                    let old_idx = (y * self.width + x) as usize;
                    let new_idx = (y * new_width + x) as usize;
                    next_cells[new_idx] = layer.cells[old_idx];
                }
            }
            layer.cells = next_cells;
            let max_hx = new_width * 2;
            let max_hy = new_height * 2;
            layer.backstitches.retain(|bs| {
                bs.start.x <= max_hx
                    && bs.start.y <= max_hy
                    && bs.end.x <= max_hx
                    && bs.end.y <= max_hy
            });
        }

        let mut next_progress = StitchProgress::new(new_width, new_height);
        for y in 0..copy_h {
            for x in 0..copy_w {
                if self.progress.is_completed(x, y) {
                    next_progress.set_completed(x, y, true);
                }
            }
        }
        next_progress.completed_backstitches = self.progress.completed_backstitches.clone();
        next_progress.parked_threads = self
            .progress
            .parked_threads
            .iter()
            .filter(|pt| pt.x < new_width && pt.y < new_height)
            .cloned()
            .collect();
        next_progress.sessions = self.progress.sessions.clone();

        self.width = new_width;
        self.height = new_height;
        self.progress = next_progress;
        self.updated_at = Utc::now();
    }

    pub fn add_layer(&mut self, name: impl Into<String>) -> usize {
        let layer = PatternLayer::new(name, self.width, self.height);
        self.layers.push(layer);
        self.active_layer = self.layers.len() - 1;
        self.updated_at = Utc::now();
        self.active_layer
    }

    pub fn duplicate_layer(&mut self, idx: usize) -> Option<usize> {
        let src = self.layers.get(idx)?.clone();
        let mut dup = src;
        dup.id = Uuid::new_v4();
        dup.name = format!("{} copy", dup.name);
        for bs in &mut dup.backstitches {
            bs.id = Uuid::new_v4();
        }
        let insert_at = idx + 1;
        self.layers.insert(insert_at, dup);
        self.active_layer = insert_at;
        self.updated_at = Utc::now();
        Some(insert_at)
    }

    pub fn delete_layer(&mut self, idx: usize) -> bool {
        if self.layers.len() <= 1 || idx >= self.layers.len() {
            return false;
        }
        self.layers.remove(idx);
        if self.active_layer >= self.layers.len() {
            self.active_layer = self.layers.len() - 1;
        }
        self.updated_at = Utc::now();
        true
    }

    /// Moves layer one step toward the top of the stack (`idx + 1`).
    pub fn move_layer_up(&mut self, idx: usize) -> bool {
        if idx + 1 >= self.layers.len() {
            return false;
        }
        self.layers.swap(idx, idx + 1);
        if self.active_layer == idx {
            self.active_layer = idx + 1;
        } else if self.active_layer == idx + 1 {
            self.active_layer = idx;
        }
        self.updated_at = Utc::now();
        true
    }

    /// Moves layer one step toward the bottom of the stack (`idx - 1`).
    pub fn move_layer_down(&mut self, idx: usize) -> bool {
        if idx == 0 || idx >= self.layers.len() {
            return false;
        }
        self.layers.swap(idx, idx - 1);
        if self.active_layer == idx {
            self.active_layer = idx - 1;
        } else if self.active_layer == idx - 1 {
            self.active_layer = idx;
        }
        self.updated_at = Utc::now();
        true
    }

    /// Merges `layers[idx]` down into `layers[idx - 1]`.
    pub fn merge_layer_down(&mut self, idx: usize) -> bool {
        if idx == 0 || idx >= self.layers.len() {
            return false;
        }
        self.merge_layers(&[idx - 1, idx]).is_some()
    }

    /// Merges 2 or more selected layers in bottom-to-top visual order into the lowest selected layer.
    /// Returns the resulting index of the merged layer.
    pub fn merge_layers(&mut self, indices: &[usize]) -> Option<usize> {
        let mut sorted: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&i| i < self.layers.len())
            .collect();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.len() < 2 {
            return None;
        }

        let target_idx = sorted[0];
        let mut merged_cells = self.layers[target_idx].cells.clone();
        let mut merged_bs = self.layers[target_idx].backstitches.clone();

        for &idx in &sorted[1..] {
            let src = &self.layers[idx];
            for (dst, &cell) in merged_cells.iter_mut().zip(src.cells.iter()) {
                if !cell.is_empty() {
                    *dst = cell;
                }
            }
            merged_bs.extend(src.backstitches.iter().cloned());
        }

        self.layers[target_idx].cells = merged_cells;
        self.layers[target_idx].backstitches = merged_bs;

        // Remove merged upper layers from highest index down so lower indices stay valid.
        for &idx in sorted[1..].iter().rev() {
            self.layers.remove(idx);
        }

        self.active_layer = target_idx.min(self.layers.len() - 1);
        self.updated_at = Utc::now();
        Some(self.active_layer)
    }

    pub fn symmetry_points(&self, x: u32, y: u32, mode: SymmetryMode) -> Vec<(u32, u32)> {
        if !self.in_bounds(x, y) {
            return Vec::new();
        }
        let mx = self.width - 1 - x;
        let my = self.height - 1 - y;
        let mut pts = vec![(x, y)];
        match mode {
            SymmetryMode::None => {}
            SymmetryMode::Horizontal => {
                if mx != x {
                    pts.push((mx, y));
                }
            }
            SymmetryMode::Vertical => {
                if my != y {
                    pts.push((x, my));
                }
            }
            SymmetryMode::Quad => {
                for p in [(mx, y), (x, my), (mx, my)] {
                    if !pts.contains(&p) {
                        pts.push(p);
                    }
                }
            }
        }
        pts
    }

    /// Computes contiguous flood-fill coordinates on `layer_idx` starting at `(start_x, start_y)`.
    pub fn flood_fill_coords(&self, layer_idx: usize, start_x: u32, start_y: u32) -> Vec<(u32, u32)> {
        let Some(layer) = self.layers.get(layer_idx) else {
            return Vec::new();
        };
        if !self.in_bounds(start_x, start_y) {
            return Vec::new();
        }
        let target = layer.cells[self.cell_index(start_x, start_y)];
        let mut visited = vec![false; (self.width * self.height) as usize];
        let mut queue = VecDeque::new();
        let mut result = Vec::new();

        let start_idx = self.cell_index(start_x, start_y);
        visited[start_idx] = true;
        queue.push_back((start_x, start_y));

        while let Some((cx, cy)) = queue.pop_front() {
            result.push((cx, cy));
            let neighbors = [
                cx.checked_sub(1).map(|nx| (nx, cy)),
                (cx + 1 < self.width).then_some((cx + 1, cy)),
                cy.checked_sub(1).map(|ny| (cx, ny)),
                (cy + 1 < self.height).then_some((cx, cy + 1)),
            ];
            for (nx, ny) in neighbors.into_iter().flatten() {
                let nidx = self.cell_index(nx, ny);
                if !visited[nidx] && layer.cells[nidx] == target {
                    visited[nidx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
        result
    }
}

/// Bresenham integer line rasterizer between two grid cells.
pub fn bresenham_line(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<(i32, i32)> {
    let mut points = Vec::new();
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let mut x = x0;
    let mut y = y0;

    loop {
        points.push((x, y));
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_compositing_respects_order_and_visibility() {
        let mut project = Project::new("Test", 4, 4);
        let c1 = project.ensure_palette_thread(ThreadId::dmc("310"));
        let c2 = project.ensure_palette_thread(ThreadId::dmc("666"));
        project.layers[0].cells[0] = StitchCell::Full(c1);
        project.add_layer("Top");
        project.layers[1].cells[0] = StitchCell::Full(c2);

        assert_eq!(project.composite_cell(0, 0), StitchCell::Full(c2));
        project.layers[1].visible = false;
        assert_eq!(project.composite_cell(0, 0), StitchCell::Full(c1));
    }

    #[test]
    fn flood_fill_finds_connected_region() {
        let mut project = Project::new("Fill", 4, 4);
        let c1 = project.ensure_palette_thread(ThreadId::dmc("310"));
        // Draw a vertical divider at x = 2
        for y in 0..4 {
            let idx = project.cell_index(2, y);
            project.layers[0].cells[idx] = StitchCell::Full(c1);
        }
        let left = project.flood_fill_coords(0, 0, 0);
        assert_eq!(left.len(), 8); // 2 columns x 4 rows
    }

    #[test]
    fn backstitch_canonicalizes_and_measures_length() {
        let b = Backstitch::new(
            HalfGridPoint::from_cell_corner(3, 0),
            HalfGridPoint::from_cell_corner(0, 4),
            0,
            1,
        );
        assert!((b.length_in_cells() - 5.0).abs() < 1e-4);
    }

    #[test]
    fn remove_palette_color_clears_and_reindexes() {
        let mut project = Project::new("Pal", 4, 4);
        let c0 = project.ensure_palette_thread(ThreadId::dmc("310"));
        let c1 = project.ensure_palette_thread(ThreadId::dmc("666"));
        let c2 = project.ensure_palette_thread(ThreadId::dmc("700"));
        project.layers[0].cells[0] = StitchCell::Full(c0);
        project.layers[0].cells[1] = StitchCell::Full(c1);
        project.layers[0].cells[2] = StitchCell::Full(c2);

        assert!(project.remove_palette_color(c1));
        assert_eq!(project.palette.len(), 2);
        assert_eq!(project.palette[1].thread_id.code, "700");
        assert_eq!(project.layers[0].cells[0], StitchCell::Full(0));
        assert_eq!(project.layers[0].cells[1], StitchCell::Empty);
        assert_eq!(project.layers[0].cells[2], StitchCell::Full(1));
    }

    #[test]
    fn replace_palette_thread_swaps_in_place_and_merges_existing() {
        let mut project = Project::new("Swap", 4, 4);
        let c0 = project.ensure_palette_thread(ThreadId::dmc("310"));
        let c1 = project.ensure_palette_thread(ThreadId::dmc("666"));
        let orig_sym = project.palette[c1 as usize].symbol;
        project.layers[0].cells[0] = StitchCell::Full(c0);
        project.layers[0].cells[1] = StitchCell::Full(c1);

        // Case A: Swap to a brand-new DMC color (preserves index & symbol)
        let swapped = project
            .replace_palette_thread(c1, ThreadId::dmc("817"))
            .unwrap();
        assert_eq!(swapped, c1);
        assert_eq!(project.palette[c1 as usize].thread_id.code, "817");
        assert_eq!(project.palette[c1 as usize].symbol, orig_sym);

        // Case B: Replace c1 with already-present c0 ("310") -> merges into c0 and shrinks palette
        let merged = project
            .replace_palette_thread(c1, ThreadId::dmc("310"))
            .unwrap();
        assert_eq!(merged, 0);
        assert_eq!(project.palette.len(), 1);
        assert_eq!(project.layers[0].cells[0], StitchCell::Full(0));
        assert_eq!(project.layers[0].cells[1], StitchCell::Full(0));
    }

    #[test]
    fn resize_canvas_preserves_stitches_and_progress() {
        let mut project = Project::new("Resize", 6, 6);
        let c0 = project.ensure_palette_thread(ThreadId::dmc("310"));
        let idx = project.cell_index(2, 3);
        project.layers[0].cells[idx] = StitchCell::Full(c0);
        project.progress.set_completed(2, 3, true);

        project.resize_canvas(12, 10);
        assert_eq!(project.width, 12);
        assert_eq!(project.height, 10);
        assert_eq!(project.composite_cell(2, 3), StitchCell::Full(c0));
        assert!(project.progress.is_completed(2, 3));

        project.resize_canvas(4, 4);
        assert_eq!(project.composite_cell(2, 3), StitchCell::Full(c0));
        assert!(project.progress.is_completed(2, 3));
    }

    #[test]
    fn merge_layers_combines_selected_bottom_to_top() {
        let mut project = Project::new("Merge", 4, 4);
        let c0 = project.ensure_palette_thread(ThreadId::dmc("310"));
        let c1 = project.ensure_palette_thread(ThreadId::dmc("666"));
        let c2 = project.ensure_palette_thread(ThreadId::dmc("700"));

        project.layers[0].cells[0] = StitchCell::Full(c0);
        project.add_layer("Mid");
        project.layers[1].cells[1] = StitchCell::Full(c1);
        project.add_layer("Top");
        project.layers[2].cells[0] = StitchCell::Full(c2); // Overwrites layer 0 at cell 0

        // Merge Layer 0 and Layer 2 (leaving Layer 1 untouched)
        let merged_idx = project.merge_layers(&[2, 0]).unwrap();
        assert_eq!(merged_idx, 0);
        assert_eq!(project.layers.len(), 2);
        assert_eq!(project.layers[0].cells[0], StitchCell::Full(c2));
        assert_eq!(project.layers[1].cells[1], StitchCell::Full(c1));
    }
}
