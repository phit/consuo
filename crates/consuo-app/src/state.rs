use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use consuo_core::{
    Backstitch, CellDelta, CommandHistory, DmcLine, EditCommand, FabricSpec, HalfGridPoint,
    PaletteIndex, ParkCorner, ParkedThread, Project, ProjectEstimate, Stash, StitchCell,
    SymmetryMode, ThreadId, bresenham_line, decode_base64,
};
use consuo_io::{
    ImageImportOptions, PdfExportOptions, PsdImportOptions, StashStore, export_oxs, export_pdf,
    import_image_file, import_oxs, import_pattern_keeper_pdf, import_psd_file, load_project,
    load_reference_image, save_project,
};
use gpui::RenderImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Design,
    Stitch,
    Stash,
    ShoppingList,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignTool {
    Pencil,
    Eraser,
    Fill,
    Eyedropper,
    Backstitch,
}

impl DesignTool {
    pub fn label(self) -> &'static str {
        match self {
            DesignTool::Pencil => "Pencil (B)",
            DesignTool::Eraser => "Eraser (E)",
            DesignTool::Fill => "Fill (G)",
            DesignTool::Eyedropper => "Picker (I)",
            DesignTool::Backstitch => "Backstitch (K)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasRenderMode {
    PixelArt,
    RealisticStitch,
    SymbolsColor,
    SymbolsBw,
}

impl CanvasRenderMode {
    pub fn label(self) -> &'static str {
        match self {
            CanvasRenderMode::PixelArt => "Pixel Art",
            CanvasRenderMode::RealisticStitch => "X-Stitch",
            CanvasRenderMode::SymbolsColor => "Color+Sym",
            CanvasRenderMode::SymbolsBw => "B&W Chart",
        }
    }

    pub fn next(self) -> Self {
        match self {
            CanvasRenderMode::PixelArt => CanvasRenderMode::RealisticStitch,
            CanvasRenderMode::RealisticStitch => CanvasRenderMode::SymbolsColor,
            CanvasRenderMode::SymbolsColor => CanvasRenderMode::SymbolsBw,
            CanvasRenderMode::SymbolsBw => CanvasRenderMode::PixelArt,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StashSort {
    ColorCard,
    DmcCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerTarget {
    DmcMatch,
    AidaColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopMenu {
    File,
    View,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StitchTool {
    MarkStitch,
    ParkThread,
}

#[derive(Debug, Clone)]
pub struct PendingImport {
    pub path: PathBuf,
    pub is_psd: bool,
    pub orig_width: u32,
    pub orig_height: u32,
    pub resize_enabled: bool,
    pub target_width: u32,
    pub target_height: u32,
    pub max_colors: Option<usize>,
    pub dither: bool,
    pub cotton_only: bool,
    pub owned_only: bool,
}

pub struct ConsuoState {
    pub mode: AppMode,
    pub project: Project,
    pub project_path: Option<PathBuf>,
    pub history: CommandHistory,
    pub stash: Stash,
    pub stash_store: Option<StashStore>,

    // Cached GPU texture for the background/tracing reference image
    pub ref_render_image: Option<Arc<RenderImage>>,
    pub ref_image_aspect: f32,

    // Cached flat composite & floss estimate (rebuilt only on pattern edits for locked 120 FPS)
    pub cached_composite: Vec<Option<(PaletteIndex, f32)>>,
    pub cached_estimate: ProjectEstimate,
    pub collapsed_groups: BTreeSet<String>,

    // Design tools & view
    pub tool: DesignTool,
    pub stitch_tool: StitchTool,
    pub render_mode: CanvasRenderMode,
    pub symmetry: SymmetryMode,
    pub active_palette_idx: Option<PaletteIndex>,
    pub highlight_active_color: bool,

    // Stitch Mode session timer & stats
    pub session_running_since: Option<Instant>,
    pub session_elapsed_secs: u64,
    pub session_stitches_marked: u32,

    // Canvas camera & overlays
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub show_minimap: bool,
    pub dragging_minimap: bool,

    // Active pointer interaction
    pub next_stroke_id: u64,
    pub current_stroke_id: Option<u64>,
    pub last_painted_cell: Option<(u32, u32)>,
    pub stitch_mark_value: bool,
    pub is_panning: bool,
    pub space_held: bool,
    pub last_pan_pos: Option<(f32, f32)>,
    pub backstitch_start: Option<HalfGridPoint>,
    pub backstitch_hover: Option<HalfGridPoint>,

    // Canvas & Fabric settings bar + top-bar dropdown menus
    pub canvas_settings_open: bool,
    pub open_menu: Option<TopMenu>,
    pub use_default_aida: bool,
    pub custom_aida_rgb: [u8; 3],

    // Layer multi-select, context menu, opacity sliders, and dock splitter
    pub selected_layers: BTreeSet<usize>,
    pub layer_context_menu: Option<(usize, gpui::Point<gpui::Pixels>)>,
    pub dragging_layer_opacity: bool,
    pub dragging_ref_opacity: bool,
    pub dragging_ref_scale: bool,
    pub moving_ref_image: bool,
    pub ref_panel_open: bool,
    pub dragging_ref_pos: bool,
    pub last_ref_drag_pos: Option<(f32, f32)>,
    pub layers_panel_height: f32,
    pub dragging_dock_splitter: bool,
    pub last_splitter_y: Option<f32>,

    // Unsaved changes guard, autosave recovery, import modal, & recent files (max 5)
    pub dirty: bool,
    pub show_close_prompt: bool,
    pub pending_recovery_path: Option<PathBuf>,
    pub pending_import: Option<PendingImport>,
    pub last_autosave_at: Instant,
    pub recent_projects: Vec<(PathBuf, String)>,

    // Search / lookup inputs
    pub active_text_field: Option<TextFieldTarget>,
    pub hex_lookup_query: String,
    pub stash_search_query: String,
    pub stash_line_filter: Option<DmcLine>,
    pub stash_owned_only: bool,
    pub stash_sort: StashSort,

    // Classic RGB/HSV color picker -> closest DMC or Aida fabric color
    pub picker_open: bool,
    pub picker_target: PickerTarget,
    pub picker_hue: f32,
    pub picker_sat: f32,
    pub picker_val: f32,
    pub picker_owned_only: bool,
    pub dragging_sv: bool,
    pub dragging_hue: bool,

    pub status_message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFieldTarget {
    HexLookup,
    StashSearch,
}

impl ConsuoState {
    pub fn new() -> Self {
        let mut project = Project::new("Untitled Pattern", 40, 40);
        // Seed a starter palette with classic DMC colors so drawing works immediately.
        let starter_codes = ["310", "Blanc", "666", "700", "796", "973", "3853", "550"];
        for code in starter_codes {
            project.ensure_palette_thread(ThreadId::dmc(code));
        }

        let (stash_store, stash, recent_projects, status_message) = match StashStore::open_default()
        {
            Ok(store) => {
                let loaded = store.load_stash().unwrap_or_default();
                let recents = store.load_recent_projects().unwrap_or_default();
                let count = loaded.owned_count();
                let msg = if count > 0 {
                    format!("Loaded {count} owned threads from stash")
                } else {
                    "Ready".to_string()
                };
                (Some(store), loaded, recents, msg)
            }
            Err(err) => (
                None,
                Stash::new(),
                Vec::new(),
                format!("Stash DB unavailable (in-memory only): {err}"),
            ),
        };

        let pending_recovery_path = StashStore::autosave_path()
            .ok()
            .filter(|p| p.exists());

        let cached_composite = project.composite_grid_with_opacity();
        let cached_estimate = ProjectEstimate::compute(&project);

        Self {
            mode: AppMode::Design,
            project,
            project_path: None,
            history: CommandHistory::new(250),
            stash,
            stash_store,
            ref_render_image: None,
            ref_image_aspect: 1.0,
            cached_composite,
            cached_estimate,
            collapsed_groups: BTreeSet::new(),
            tool: DesignTool::Pencil,
            stitch_tool: StitchTool::MarkStitch,
            render_mode: CanvasRenderMode::PixelArt,
            symmetry: SymmetryMode::None,
            active_palette_idx: Some(0),
            highlight_active_color: false,
            session_running_since: None,
            session_elapsed_secs: 0,
            session_stitches_marked: 0,
            zoom: 16.0,
            pan_x: 32.0,
            pan_y: 32.0,
            show_minimap: true,
            dragging_minimap: false,
            next_stroke_id: 1,
            current_stroke_id: None,
            last_painted_cell: None,
            stitch_mark_value: true,
            is_panning: false,
            space_held: false,
            last_pan_pos: None,
            backstitch_start: None,
            backstitch_hover: None,
            canvas_settings_open: false,
            open_menu: None,
            use_default_aida: true,
            custom_aida_rgb: FabricSpec::default().color_rgb,
            selected_layers: BTreeSet::from([0]),
            layer_context_menu: None,
            dragging_layer_opacity: false,
            dragging_ref_opacity: false,
            dragging_ref_scale: false,
            moving_ref_image: false,
            ref_panel_open: true,
            dragging_ref_pos: false,
            last_ref_drag_pos: None,
            layers_panel_height: 165.0,
            dragging_dock_splitter: false,
            last_splitter_y: None,
            dirty: false,
            show_close_prompt: false,
            pending_recovery_path,
            pending_import: None,
            last_autosave_at: Instant::now(),
            recent_projects,
            active_text_field: None,
            hex_lookup_query: String::new(),
            stash_search_query: String::new(),
            stash_line_filter: None,
            stash_owned_only: false,
            stash_sort: StashSort::ColorCard,
            picker_open: true,
            picker_target: PickerTarget::DmcMatch,
            picker_hue: 12.0,
            picker_sat: 0.72,
            picker_val: 0.86,
            picker_owned_only: false,
            dragging_sv: false,
            dragging_hue: false,
            status_message,
        }
    }

    pub fn invalidate_render_cache(&mut self) {
        self.cached_composite = self.project.composite_grid_with_opacity();
        self.cached_estimate = ProjectEstimate::compute(&self.project);
    }

    pub fn collapse_hidden_groups(&mut self) {
        self.collapsed_groups.clear();
        let mut group_any_visible: std::collections::HashMap<String, bool> =
            std::collections::HashMap::new();
        for layer in &self.project.layers {
            if let Some(g) = &layer.group {
                let entry = group_any_visible.entry(g.clone()).or_insert(false);
                if layer.visible {
                    *entry = true;
                }
            }
        }
        for (g, any_vis) in group_any_visible {
            if !any_vis {
                self.collapsed_groups.insert(g);
            }
        }
    }

    pub fn toggle_group_visibility(&mut self, group_name: &str) {
        let any_visible = self
            .project
            .layers
            .iter()
            .any(|l| l.group.as_deref() == Some(group_name) && l.visible);
        let next = !any_visible;
        for layer in &mut self.project.layers {
            if layer.group.as_deref() == Some(group_name) {
                layer.visible = next;
            }
        }
        self.dirty = true;
        self.invalidate_render_cache();
    }

    pub fn begin_stroke(&mut self) -> u64 {
        let id = self.next_stroke_id;
        self.next_stroke_id += 1;
        self.current_stroke_id = Some(id);
        self.last_painted_cell = None;
        id
    }

    pub fn end_stroke(&mut self) {
        self.current_stroke_id = None;
        self.last_painted_cell = None;
        self.is_panning = false;
        self.last_pan_pos = None;
        self.dragging_ref_pos = false;
        self.last_ref_drag_pos = None;
    }

    pub fn paint_cell_with_active_tool(&mut self, cx: u32, cy: u32) {
        if !self.project.in_bounds(cx, cy) {
            return;
        }
        let layer_idx = self.project.active_layer;
        if self
            .project
            .layers
            .get(layer_idx)
            .map_or(true, |l| l.locked || !l.visible)
        {
            self.status_message = "Active layer is locked or hidden".to_string();
            return;
        }

        match self.tool {
            DesignTool::Pencil | DesignTool::Eraser => {
                let target_cell = if self.tool == DesignTool::Eraser {
                    StitchCell::Empty
                } else if let Some(pal) = self.active_palette_idx {
                    StitchCell::Full(pal)
                } else {
                    return;
                };

                let stroke_id = self.current_stroke_id.unwrap_or_else(|| self.begin_stroke());
                let points: Vec<(i32, i32)> = if let Some((lx, ly)) = self.last_painted_cell {
                    bresenham_line(lx as i32, ly as i32, cx as i32, cy as i32)
                } else {
                    vec![(cx as i32, cy as i32)]
                };
                self.last_painted_cell = Some((cx, cy));

                let mut deltas = Vec::new();
                for (px, py) in points {
                    if px < 0 || py < 0 {
                        continue;
                    }
                    for (sx, sy) in self.project.symmetry_points(px as u32, py as u32, self.symmetry) {
                        let idx = self.project.cell_index(sx, sy);
                        let before = self.project.layers[layer_idx].cells[idx];
                        if before != target_cell {
                            deltas.push(CellDelta {
                                x: sx,
                                y: sy,
                                before,
                                after: target_cell,
                            });
                        }
                    }
                }
                if !deltas.is_empty() {
                    self.history.execute(
                        &mut self.project,
                        EditCommand::PaintCells {
                            layer_index: layer_idx,
                            deltas,
                            stroke_id: Some(stroke_id),
                        },
                    );
                    self.dirty = true;
                    self.invalidate_render_cache();
                }
            }
            DesignTool::Fill => {
                let Some(pal) = self.active_palette_idx else {
                    return;
                };
                let target_cell = StitchCell::Full(pal);
                let coords = self.project.flood_fill_coords(layer_idx, cx, cy);
                let mut deltas = Vec::with_capacity(coords.len());
                for (fx, fy) in coords {
                    let idx = self.project.cell_index(fx, fy);
                    let before = self.project.layers[layer_idx].cells[idx];
                    if before != target_cell {
                        deltas.push(CellDelta {
                            x: fx,
                            y: fy,
                            before,
                            after: target_cell,
                        });
                    }
                }
                if !deltas.is_empty() {
                    self.history.execute(
                        &mut self.project,
                        EditCommand::PaintCells {
                            layer_index: layer_idx,
                            deltas,
                            stroke_id: None,
                        },
                    );
                    self.dirty = true;
                    self.invalidate_render_cache();
                }
            }
            DesignTool::Eyedropper => {
                if let StitchCell::Full(pal) = self.project.composite_cell(cx, cy) {
                    self.active_palette_idx = Some(pal);
                    if let Some(entry) = self.project.palette.get(pal as usize) {
                        self.status_message = format!("Picked {} — {}", entry.thread_id, entry.name);
                    }
                }
            }
            DesignTool::Backstitch => {}
        }
    }

    pub fn commit_backstitch(&mut self, start: HalfGridPoint, end: HalfGridPoint) {
        if start == end {
            return;
        }
        let Some(pal) = self.active_palette_idx else {
            return;
        };
        let layer_idx = self.project.active_layer;
        let strands = self
            .project
            .palette
            .get(pal as usize)
            .map_or(1, |p| p.backstitch_strands);
        let bs = Backstitch::new(start, end, pal, strands);
        self.history.execute(
            &mut self.project,
            EditCommand::AddBackstitch {
                layer_index: layer_idx,
                backstitch: bs,
            },
        );
        self.dirty = true;
        self.invalidate_render_cache();
    }

    pub fn adjust_stash(&mut self, id: &ThreadId, delta: i32) {
        self.stash.adjust_skeins(id, delta);
        if let (Some(store), Some(entry)) = (&self.stash_store, self.stash.get(id)) {
            let _ = store.upsert_entry(entry);
        }
    }

    pub fn remove_palette_entry(&mut self, index: PaletteIndex) {
        let removed_label = self
            .project
            .palette
            .get(index as usize)
            .map(|e| format!("{}", e.thread_id));
        if self.project.remove_palette_color(index) {
            self.history.clear();
            self.active_palette_idx = match self.active_palette_idx {
                Some(active) if active == index => {
                    (!self.project.palette.is_empty()).then_some(index.min(self.project.palette.len() as u16 - 1))
                }
                Some(active) if active > index => Some(active - 1),
                other => other,
            };
            if let Some(label) = removed_label {
                self.status_message = format!("Removed {label} from project palette");
            }
            self.dirty = true;
            self.invalidate_render_cache();
        }
    }

    pub fn clean_unused_palette(&mut self) {
        let removed = self.project.remove_unused_palette_colors();
        if removed > 0 {
            self.history.clear();
            self.active_palette_idx = (!self.project.palette.is_empty()).then_some(0);
            self.status_message = format!("Removed {removed} unused palette color(s)");
            self.dirty = true;
            self.invalidate_render_cache();
        } else {
            self.status_message = "No unused colors in palette".to_string();
        }
    }

    pub fn replace_active_palette_color(&mut self, new_thread_id: ThreadId) {
        let Some(active_idx) = self.active_palette_idx else {
            let idx = self.project.ensure_palette_thread(new_thread_id.clone());
            self.active_palette_idx = Some(idx);
            self.status_message = format!("Added {new_thread_id} to project palette");
            self.dirty = true;
            self.invalidate_render_cache();
            return;
        };
        let old_label = self
            .project
            .palette
            .get(active_idx as usize)
            .map(|e| format!("{}", e.thread_id))
            .unwrap_or_default();
        if let Some(new_idx) = self
            .project
            .replace_palette_thread(active_idx, new_thread_id.clone())
        {
            self.history.clear();
            self.active_palette_idx = Some(new_idx);
            self.status_message = format!("Replaced {old_label} with {new_thread_id}");
            self.dirty = true;
            self.invalidate_render_cache();
        }
    }

    pub fn resize_canvas(&mut self, new_w: u32, new_h: u32) {
        self.project.resize_canvas(new_w, new_h);
        self.history.clear();
        self.dirty = true;
        self.invalidate_render_cache();
        self.status_message = format!(
            "Canvas resized to {}×{}",
            self.project.width, self.project.height
        );
    }

    pub fn set_fabric_count(&mut self, count: u8, over_threads: u8) {
        self.project.fabric.count = count;
        self.project.fabric.over_threads = over_threads;
        self.dirty = true;
        self.invalidate_render_cache();
        self.status_message = format!("Fabric set to {count}ct (over {over_threads})");
    }

    pub fn toggle_default_aida(&mut self) {
        self.use_default_aida = !self.use_default_aida;
        self.dirty = true;
        if self.use_default_aida {
            self.project.fabric.color_rgb = FabricSpec::default().color_rgb;
            self.status_message = "Aida color reset to default (#F8F5EE)".to_string();
        } else {
            self.project.fabric.color_rgb = self.custom_aida_rgb;
            self.status_message = "Using custom Aida color".to_string();
        }
    }

    pub fn apply_picker_to_aida(&mut self) {
        let rgb_col = hsv_to_rgb(self.picker_hue, self.picker_sat, self.picker_val);
        self.custom_aida_rgb = rgb_col;
        self.use_default_aida = false;
        self.project.fabric.color_rgb = rgb_col;
        self.dirty = true;
    }

    pub fn select_layer(&mut self, idx: usize, multi: bool) {
        if idx >= self.project.layers.len() {
            return;
        }
        if multi {
            if self.selected_layers.contains(&idx) && self.selected_layers.len() > 1 {
                self.selected_layers.remove(&idx);
                if self.project.active_layer == idx {
                    if let Some(&next) = self.selected_layers.iter().next_back() {
                        self.project.active_layer = next;
                    }
                }
            } else {
                self.selected_layers.insert(idx);
                self.project.active_layer = idx;
            }
        } else {
            self.selected_layers.clear();
            self.selected_layers.insert(idx);
            self.project.active_layer = idx;
        }
    }

    pub fn sync_selected_layers_to_active(&mut self) {
        let active = self
            .project
            .active_layer
            .min(self.project.layers.len().saturating_sub(1));
        self.project.active_layer = active;
        self.selected_layers.clear();
        self.selected_layers.insert(active);
    }

    pub fn merge_selected_layers(&mut self) {
        let indices: Vec<usize> = self.selected_layers.iter().copied().collect();
        let count = indices.len();
        if let Some(merged_idx) = self.project.merge_layers(&indices) {
            self.history.clear();
            self.project.active_layer = merged_idx;
            self.sync_selected_layers_to_active();
            self.dirty = true;
            self.invalidate_render_cache();
            self.status_message = format!("Merged {count} selected layers");
        }
    }

    pub fn new_project(&mut self) {
        let mut project = Project::new("Untitled Pattern", 40, 40);
        for code in ["310", "Blanc", "666", "700", "796", "973", "3853", "550"] {
            project.ensure_palette_thread(ThreadId::dmc(code));
        }
        self.project = project;
        self.project_path = None;
        self.history.clear();
        self.ref_render_image = None;
        self.moving_ref_image = false;
        self.active_palette_idx = Some(0);
        self.use_default_aida = true;
        self.dirty = false;
        self.collapsed_groups.clear();
        StashStore::clear_autosave();
        self.sync_selected_layers_to_active();
        self.invalidate_render_cache();
        self.pan_x = 32.0;
        self.pan_y = 32.0;
        self.zoom = 16.0;
        self.status_message = "Created new 40×40 pattern".to_string();
    }

    pub fn reset_view(&mut self) {
        self.zoom = 16.0;
        self.pan_x = 32.0;
        self.pan_y = 32.0;
        self.status_message = "View reset".to_string();
    }

    pub fn toggle_session_timer(&mut self) {
        if let Some(started) = self.session_running_since.take() {
            self.session_elapsed_secs += started.elapsed().as_secs();
        } else {
            self.session_running_since = Some(Instant::now());
        }
    }

    pub fn reset_session_timer(&mut self) {
        self.session_running_since = None;
        self.session_elapsed_secs = 0;
        self.session_stitches_marked = 0;
    }

    pub fn current_session_secs(&self) -> u64 {
        self.session_elapsed_secs
            + self
                .session_running_since
                .map_or(0, |s| s.elapsed().as_secs())
    }

    pub fn toggle_parked_thread(&mut self, cx: u32, cy: u32) {
        if let Some(pos) = self
            .project
            .progress
            .parked_threads
            .iter()
            .position(|p| p.x == cx && p.y == cy)
        {
            self.project.progress.parked_threads.remove(pos);
            self.dirty = true;
            self.status_message = format!("Removed parked thread at ({}, {})", cx + 1, cy + 1);
        } else if let Some(pal) = self.active_palette_idx {
            self.project.progress.parked_threads.push(ParkedThread {
                x: cx,
                y: cy,
                corner: ParkCorner::TopLeft,
                palette_index: pal,
            });
            self.dirty = true;
            self.status_message = format!("Parked thread at ({}, {})", cx + 1, cy + 1);
        }
    }

    /// Finds the nearest visible backstitch within `max_dist_cells` of `(cell_x, cell_y)` and toggles it.
    pub fn try_toggle_nearest_backstitch(&mut self, cell_x: f32, cell_y: f32, max_dist_cells: f32) -> bool {
        let mut best: Option<(uuid::Uuid, f32)> = None;
        for bs in self.project.visible_backstitches() {
            let x1 = bs.start.x as f32 * 0.5;
            let y1 = bs.start.y as f32 * 0.5;
            let x2 = bs.end.x as f32 * 0.5;
            let y2 = bs.end.y as f32 * 0.5;
            let dist = point_to_segment_dist(cell_x, cell_y, x1, y1, x2, y2);
            if dist <= max_dist_cells && best.map_or(true, |(_, bd)| dist < bd) {
                best = Some((bs.id, dist));
            }
        }
        if let Some((id, _)) = best {
            let done = self.project.progress.toggle_backstitch(id);
            self.dirty = true;
            self.status_message = if done {
                "Marked backstitch complete".to_string()
            } else {
                "Unmarked backstitch".to_string()
            };
            true
        } else {
            false
        }
    }

    pub fn rebuild_reference_render_image(&mut self) {
        let Some(ref_img) = &self.project.reference_image else {
            self.ref_render_image = None;
            return;
        };
        let Some(png_bytes) = decode_base64(&ref_img.png_base64) else {
            self.ref_render_image = None;
            return;
        };
        let Ok(dyn_img) = image::load_from_memory(&png_bytes) else {
            self.ref_render_image = None;
            return;
        };
        let mut rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        self.ref_image_aspect = if h > 0 { w as f32 / h as f32 } else { 1.0 };

        // GPUI RenderImage expects BGRA8; also bake reference opacity into alpha channel.
        let opacity = ref_img.opacity.clamp(0.0, 1.0);
        for px in rgba.pixels_mut() {
            let [r, g, b, a] = px.0;
            let new_a = ((a as f32) * opacity).round().clamp(0.0, 255.0) as u8;
            px.0 = [b, g, r, new_a];
        }
        let frame = image::Frame::new(rgba);
        self.ref_render_image = Some(Arc::new(RenderImage::new(vec![frame])));
    }

    pub fn load_reference_image_from_path(&mut self, path: &std::path::Path) {
        match load_reference_image(path) {
            Ok(ref_img) => {
                let name = ref_img.name.clone();
                self.project.reference_image = Some(ref_img);
                self.ref_panel_open = true;
                self.rebuild_reference_render_image();
                self.dirty = true;
                self.status_message = format!("Loaded reference image: {name}");
            }
            Err(err) => self.status_message = format!("Reference image failed: {err}"),
        }
    }

    pub fn record_recent(&mut self, path: &std::path::Path) {
        if let Some(store) = &self.stash_store {
            let _ = store.record_recent_project(path, &self.project.title);
            if let Ok(recents) = store.load_recent_projects() {
                self.recent_projects = recents;
            }
        }
    }

    pub fn open_project_path(&mut self, path: PathBuf) {
        match load_project(&path) {
            Ok(project) => {
                self.project = project;
                self.project_path = Some(path.clone());
                self.history.clear();
                self.active_palette_idx = (!self.project.palette.is_empty()).then_some(0);
                self.sync_selected_layers_to_active();
                self.collapse_hidden_groups();
                self.moving_ref_image = false;
                self.dirty = false;
                StashStore::clear_autosave();
                self.rebuild_reference_render_image();
                self.invalidate_render_cache();
                self.record_recent(&path);
                self.status_message = format!("Opened {}", path.display());
            }
            Err(err) => self.status_message = format!("Open failed: {err}"),
        }
    }

    pub fn save_project_to_path(&mut self, path: PathBuf) {
        match save_project(&self.project, &path) {
            Ok(()) => {
                self.project_path = Some(path.clone());
                self.dirty = false;
                StashStore::clear_autosave();
                self.record_recent(&path);
                self.status_message = format!("Saved {}", path.display());
            }
            Err(err) => self.status_message = format!("Save failed: {err}"),
        }
    }

    pub fn prepare_png_import(&mut self, path: PathBuf) {
        let (orig_w, orig_h) = image::image_dimensions(&path).unwrap_or((64, 64));
        let resize_enabled = orig_w > 150 || orig_h > 150;
        let (tw, th) = if resize_enabled {
            let scale = 100.0 / orig_w.max(orig_h) as f32;
            (
                ((orig_w as f32 * scale).round() as u32).max(4),
                ((orig_h as f32 * scale).round() as u32).max(4),
            )
        } else {
            (orig_w, orig_h)
        };
        self.pending_import = Some(PendingImport {
            path,
            is_psd: false,
            orig_width: orig_w,
            orig_height: orig_h,
            resize_enabled,
            target_width: tw,
            target_height: th,
            max_colors: None,
            dither: false,
            cotton_only: true,
            owned_only: false,
        });
    }

    pub fn prepare_psd_import(&mut self, path: PathBuf) {
        self.pending_import = Some(PendingImport {
            path,
            is_psd: true,
            orig_width: 0,
            orig_height: 0,
            resize_enabled: false,
            target_width: 0,
            target_height: 0,
            max_colors: None,
            dither: false,
            cotton_only: true,
            owned_only: false,
        });
    }

    pub fn execute_pending_import(&mut self) {
        let Some(cfg) = self.pending_import.take() else {
            return;
        };
        let title = cfg
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported Pattern")
            .to_string();

        if cfg.is_psd {
            let opts = PsdImportOptions {
                title,
                cotton_only: cfg.cotton_only,
                owned_only: cfg.owned_only && self.stash.owned_count() > 0,
                ..Default::default()
            };
            match import_psd_file(&cfg.path, &opts, Some(&self.stash)) {
                Ok(project) => {
                    let layers = project.layers.len();
                    let colors = project.palette.len();
                    let w = project.width;
                    let h = project.height;
                    self.project = project;
                    self.project_path = None;
                    self.history.clear();
                    self.ref_render_image = None;
                    self.moving_ref_image = false;
                    self.active_palette_idx = (!self.project.palette.is_empty()).then_some(0);
                    self.sync_selected_layers_to_active();
                    self.collapse_hidden_groups();
                    self.dirty = true;
                    self.invalidate_render_cache();
                    self.pan_x = 24.0;
                    self.pan_y = 24.0;
                    self.status_message = format!(
                        "Imported {w}×{h} PSD ({layers} layers, {colors} DMC colors)"
                    );
                }
                Err(err) => self.status_message = format!("PSD import failed: {err}"),
            }
        } else {
            let opts = ImageImportOptions {
                title,
                target_size: cfg.resize_enabled.then_some((cfg.target_width, cfg.target_height)),
                pixel_art_mode: !cfg.resize_enabled,
                cotton_only: cfg.cotton_only,
                owned_only: cfg.owned_only && self.stash.owned_count() > 0,
                max_colors: cfg.max_colors,
                dither: cfg.dither,
                ..Default::default()
            };
            match import_image_file(&cfg.path, &opts, Some(&self.stash)) {
                Ok(project) => {
                    let colors = project.palette.len();
                    let w = project.width;
                    let h = project.height;
                    self.project = project;
                    self.project_path = None;
                    self.history.clear();
                    self.ref_render_image = None;
                    self.moving_ref_image = false;
                    self.active_palette_idx = (!self.project.palette.is_empty()).then_some(0);
                    self.sync_selected_layers_to_active();
                    self.collapsed_groups.clear();
                    self.dirty = true;
                    self.invalidate_render_cache();
                    self.pan_x = 24.0;
                    self.pan_y = 24.0;
                    self.status_message =
                        format!("Imported {w}×{h} image mapped to {colors} DMC colors");
                }
                Err(err) => self.status_message = format!("Image import failed: {err}"),
            }
        }
    }

    pub fn import_oxs_from_path(&mut self, path: &std::path::Path) {
        match import_oxs(path) {
            Ok(project) => {
                self.project = project;
                self.project_path = None;
                self.history.clear();
                self.active_palette_idx = (!self.project.palette.is_empty()).then_some(0);
                self.sync_selected_layers_to_active();
                self.collapsed_groups.clear();
                self.dirty = true;
                self.invalidate_render_cache();
                self.status_message = format!("Imported OXS from {}", path.display());
            }
            Err(err) => self.status_message = format!("OXS import failed: {err}"),
        }
    }

    pub fn import_pk_pdf_from_path(&mut self, path: &std::path::Path) {
        match import_pattern_keeper_pdf(path) {
            Ok(project) => {
                let w = project.width;
                let h = project.height;
                let colors = project.palette.len();
                self.project = project;
                self.project_path = None;
                self.history.clear();
                self.ref_render_image = None;
                self.moving_ref_image = false;
                self.active_palette_idx = (!self.project.palette.is_empty()).then_some(0);
                self.sync_selected_layers_to_active();
                self.collapsed_groups.clear();
                self.dirty = true;
                self.invalidate_render_cache();
                self.pan_x = 24.0;
                self.pan_y = 24.0;
                let stitches = self.cached_estimate.total_full_stitches;
                self.status_message = format!(
                    "Imported {w}×{h} Pattern Keeper PDF ({colors} DMC colors, {stitches} stitches)"
                );
            }
            Err(err) => self.status_message = format!("Pattern Keeper PDF import failed: {err}"),
        }
    }

    pub fn export_oxs_to_path(&mut self, path: &std::path::Path) {
        match export_oxs(&self.project, path) {
            Ok(()) => self.status_message = format!("Exported OXS to {}", path.display()),
            Err(err) => self.status_message = format!("OXS export failed: {err}"),
        }
    }

    pub fn maybe_autosave(&mut self) {
        if !self.dirty || self.last_autosave_at.elapsed().as_secs() < 30 {
            return;
        }
        if let Ok(path) = StashStore::autosave_path() {
            if save_project(&self.project, &path).is_ok() {
                self.last_autosave_at = Instant::now();
            }
        }
    }

    pub fn recover_autosave(&mut self) {
        if let Some(path) = self.pending_recovery_path.take() {
            match load_project(&path) {
                Ok(project) => {
                    self.project = project;
                    self.project_path = None;
                    self.history.clear();
                    self.active_palette_idx = (!self.project.palette.is_empty()).then_some(0);
                    self.sync_selected_layers_to_active();
                    self.collapse_hidden_groups();
                    self.rebuild_reference_render_image();
                    self.invalidate_render_cache();
                    self.dirty = true;
                    self.status_message = "Recovered unsaved work from autosave".to_string();
                }
                Err(err) => {
                    self.status_message = format!("Recovery failed: {err}");
                }
            }
            StashStore::clear_autosave();
        }
    }

    pub fn discard_autosave(&mut self) {
        self.pending_recovery_path = None;
        StashStore::clear_autosave();
    }

    pub fn window_title(&self) -> String {
        let name = self
            .project_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or(&self.project.title);
        if self.dirty {
            format!("{name} • — Consuo")
        } else {
            format!("{name} — Consuo")
        }
    }

    pub fn export_pdf_to_path(&mut self, path: &std::path::Path, color_blocks: bool) {
        let opts = PdfExportOptions {
            color_blocks,
            ..Default::default()
        };
        match export_pdf(&self.project, path, &opts) {
            Ok(()) => self.status_message = format!("Exported PDF chart to {}", path.display()),
            Err(err) => self.status_message = format!("PDF export failed: {err}"),
        }
    }
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

fn point_to_segment_dist(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-6 {
        return ((px - x1).powi(2) + (py - y1).powi(2)).sqrt();
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = x1 + t * dx;
    let proj_y = y1 + t * dy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}
