#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod color_picker;
mod icons;
mod state;
mod theme;
mod ui;

use consuo_core::HalfGridPoint;
use gpui::{
    App, AppContext, Application, Bounds, Context, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement, PathPromptOptions, Pixels, Point, Render, SharedString, Styled, Window,
    WindowBounds, WindowOptions, div, px, size,
};

use crate::canvas::render_stitch_canvas;
use crate::icons::ConsuoAssets;
use crate::state::{AppMode, ConsuoState, DesignTool, PickerTarget, StitchTool, TextFieldTarget};
use crate::theme::{bg_app, text_primary};
use crate::ui::{
    render_canvas_settings_bar, render_close_prompt_modal, render_import_modal,
    render_layer_context_menu, render_left_tool_rail, render_recovery_modal, render_right_dock,
    render_shopping_list_view, render_stash_view, render_status_bar, render_top_bar,
    render_top_menu_dropdown,
};

pub struct ConsuoApp {
    pub state: ConsuoState,
    pub focus_handle: FocusHandle,
    pub last_window_title: String,
    pub last_canvas_origin: Option<Point<Pixels>>,
    pub last_canvas_bounds: Option<Bounds<Pixels>>,
    pub last_minimap_bounds: Option<Bounds<Pixels>>,
    pub last_sv_bounds: Option<Bounds<Pixels>>,
    pub last_hue_bounds: Option<Bounds<Pixels>>,
    pub last_layer_op_bounds: Option<Bounds<Pixels>>,
    pub last_ref_op_bounds: Option<Bounds<Pixels>>,
    pub last_ref_scale_bounds: Option<Bounds<Pixels>>,
}

impl ConsuoApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // Periodic background ticker for 30s autosave and live Stitch Mode session timer
        cx.spawn(async |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let keep_going = weak
                    .update(cx, |this, cx| {
                        this.state.maybe_autosave();
                        if this.state.session_running_since.is_some() {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        })
        .detach();

        Self {
            state: ConsuoState::new(),
            focus_handle: cx.focus_handle(),
            last_window_title: String::new(),
            last_canvas_origin: None,
            last_canvas_bounds: None,
            last_minimap_bounds: None,
            last_sv_bounds: None,
            last_hue_bounds: None,
            last_layer_op_bounds: None,
            last_ref_op_bounds: None,
            last_ref_scale_bounds: None,
        }
    }

    pub fn spawn_open_dialog<Apply>(
        cx: &mut Context<Self>,
        prompt: &'static str,
        apply: Apply,
    ) where
        Apply: FnOnce(&mut Self, std::path::PathBuf, &mut Context<Self>) + 'static,
    {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(SharedString::from(prompt)),
        });
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = weak.update(cx, |this, cx| {
                        apply(this, path, cx);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn spawn_save_dialog<Apply>(
        &self,
        cx: &mut Context<Self>,
        suggested_name: String,
        apply: Apply,
    ) where
        Apply: FnOnce(&mut Self, std::path::PathBuf, &mut Context<Self>) + 'static,
    {
        let dir = self
            .state
            .project_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let receiver = cx.prompt_for_new_path(&dir, Some(&suggested_name));
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(path))) = receiver.await {
                let _ = weak.update(cx, |this, cx| {
                    apply(this, path, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn open_project_async(&mut self, cx: &mut Context<Self>) {
        Self::spawn_open_dialog(cx, "Open Consuo Project (.consuo.svg)", |this, path, _| {
            this.state.open_project_path(path);
        });
    }

    pub fn save_project_async(
        &mut self,
        close_window_on_save: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(existing) = self.state.project_path.clone() {
            self.state.save_project_to_path(existing);
            if close_window_on_save && !self.state.dirty {
                self.state.show_close_prompt = false;
                window.remove_window();
            }
            cx.notify();
            return;
        }
        let default_name = format!("{}.consuo.svg", self.state.project.title.replace(' ', "_"));
        let dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let receiver = cx.prompt_for_new_path(&dir, Some(&default_name));
        let window_handle = window.window_handle();
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(path))) = receiver.await {
                let mut should_close = false;
                let _ = weak.update(cx, |this, cx| {
                    this.state.save_project_to_path(path);
                    if close_window_on_save && !this.state.dirty {
                        this.state.show_close_prompt = false;
                        should_close = true;
                    }
                    cx.notify();
                });
                if should_close {
                    let _ = window_handle.update(cx, |_, window, _| {
                        window.remove_window();
                    });
                }
            }
        })
        .detach();
    }

    pub fn load_reference_image_async(&mut self, cx: &mut Context<Self>) {
        Self::spawn_open_dialog(cx, "Select Reference Image", |this, path, _| {
            this.state.load_reference_image_from_path(&path);
        });
    }

    pub fn import_png_async(&mut self, cx: &mut Context<Self>) {
        Self::spawn_open_dialog(cx, "Import PNG / Image", |this, path, _| {
            this.state.prepare_png_import(path);
        });
    }

    pub fn import_psd_async(&mut self, cx: &mut Context<Self>) {
        Self::spawn_open_dialog(cx, "Import Photoshop (.psd)", |this, path, _| {
            this.state.prepare_psd_import(path);
        });
    }

    pub fn import_oxs_async(&mut self, cx: &mut Context<Self>) {
        Self::spawn_open_dialog(cx, "Import OXS Chart", |this, path, _| {
            this.state.import_oxs_from_path(&path);
        });
    }

    pub fn import_pk_pdf_async(&mut self, cx: &mut Context<Self>) {
        Self::spawn_open_dialog(cx, "Import Pattern Keeper PDF", |this, path, _| {
            this.state.import_pk_pdf_from_path(&path);
        });
    }

    pub fn export_oxs_async(&mut self, cx: &mut Context<Self>) {
        let default_name = format!("{}.oxs", self.state.project.title.replace(' ', "_"));
        self.spawn_save_dialog(cx, default_name, |this, path, _| {
            this.state.export_oxs_to_path(&path);
        });
    }

    pub fn export_pdf_async(&mut self, color_blocks: bool, cx: &mut Context<Self>) {
        let suffix = if color_blocks { "color" } else { "bw" };
        let default_name = format!("{}_{suffix}.pdf", self.state.project.title.replace(' ', "_"));
        self.spawn_save_dialog(cx, default_name, move |this, path, _| {
            this.state.export_pdf_to_path(&path, color_blocks);
        });
    }

    pub fn jump_camera_from_minimap(&mut self, pos: Point<Pixels>) {
        let (Some(mb), Some(cb)) = (self.last_minimap_bounds, self.last_canvas_bounds) else {
            return;
        };
        let mw = f32::from(mb.size.width).max(1.0);
        let mh = f32::from(mb.size.height).max(1.0);
        let fx = (f32::from(pos.x - mb.origin.x) / mw).clamp(0.0, 1.0);
        let fy = (f32::from(pos.y - mb.origin.y) / mh).clamp(0.0, 1.0);

        let target_cell_x = fx * self.state.project.width as f32;
        let target_cell_y = fy * self.state.project.height as f32;
        let view_w = f32::from(cb.size.width);
        let view_h = f32::from(cb.size.height);

        self.state.pan_x = view_w * 0.5 - target_cell_x * self.state.zoom;
        self.state.pan_y = view_h * 0.5 - target_cell_y * self.state.zoom;
    }

    pub fn update_layer_opacity_from_position(&mut self, pos: Point<Pixels>) {
        if let Some(b) = self.last_layer_op_bounds {
            let w = f32::from(b.size.width).max(1.0);
            let frac = (f32::from(pos.x - b.origin.x) / w).clamp(0.05, 1.0);
            let idx = self.state.project.active_layer;
            if let Some(layer) = self.state.project.layers.get_mut(idx) {
                layer.opacity = frac;
                self.state.dirty = true;
                self.state.invalidate_render_cache();
            }
        }
    }

    pub fn update_ref_opacity_from_position(&mut self, pos: Point<Pixels>) {
        if let Some(b) = self.last_ref_op_bounds {
            let w = f32::from(b.size.width).max(1.0);
            let frac = (f32::from(pos.x - b.origin.x) / w).clamp(0.05, 1.0);
            if let Some(r) = &mut self.state.project.reference_image {
                r.opacity = frac;
                self.state.dirty = true;
            }
            self.state.rebuild_reference_render_image();
        }
    }

    pub fn update_ref_scale_from_position(&mut self, pos: Point<Pixels>) {
        if let Some(b) = self.last_ref_scale_bounds {
            let w = f32::from(b.size.width).max(1.0);
            let frac = (f32::from(pos.x - b.origin.x) / w).clamp(0.0, 1.0);
            // Maps 0..1 -> 20%..300%
            let scale = 0.2 + frac * 2.8;
            if let Some(r) = &mut self.state.project.reference_image {
                r.scale = scale;
                self.state.dirty = true;
            }
        }
    }

    pub fn update_sv_from_position(&mut self, pos: Point<Pixels>) {
        if let Some(b) = self.last_sv_bounds {
            let w = f32::from(b.size.width).max(1.0);
            let h = f32::from(b.size.height).max(1.0);
            let s = (f32::from(pos.x - b.origin.x) / w).clamp(0.0, 1.0);
            let v = (1.0 - f32::from(pos.y - b.origin.y) / h).clamp(0.0, 1.0);
            self.state.picker_sat = s;
            self.state.picker_val = v;
            if self.state.picker_target == PickerTarget::AidaColor {
                self.state.apply_picker_to_aida();
            }
        }
    }

    pub fn update_hue_from_position(&mut self, pos: Point<Pixels>) {
        if let Some(b) = self.last_hue_bounds {
            let w = f32::from(b.size.width).max(1.0);
            let hue = (f32::from(pos.x - b.origin.x) / w).clamp(0.0, 1.0) * 360.0;
            self.state.picker_hue = hue;
            if self.state.picker_target == PickerTarget::AidaColor {
                self.state.apply_picker_to_aida();
            }
        }
    }

    pub fn screen_to_cell(&self, local_x: f32, local_y: f32) -> Option<(u32, u32)> {
        let gx = ((local_x - self.state.pan_x) / self.state.zoom).floor();
        let gy = ((local_y - self.state.pan_y) / self.state.zoom).floor();
        if gx >= 0.0 && gy >= 0.0 {
            let cx = gx as u32;
            let cy = gy as u32;
            if self.state.project.in_bounds(cx, cy) {
                return Some((cx, cy));
            }
        }
        None
    }

    pub fn screen_to_half_grid(&self, local_x: f32, local_y: f32) -> Option<HalfGridPoint> {
        let hx = (((local_x - self.state.pan_x) / self.state.zoom) * 2.0).round();
        let hy = (((local_y - self.state.pan_y) / self.state.zoom) * 2.0).round();
        if hx >= 0.0
            && hy >= 0.0
            && (hx as u32) <= self.state.project.width * 2
            && (hy as u32) <= self.state.project.height * 2
        {
            Some(HalfGridPoint::new(hx as u32, hy as u32))
        } else {
            None
        }
    }

    pub fn handle_canvas_left_down(&mut self, local_x: f32, local_y: f32) {
        match self.state.mode {
            AppMode::Design => {
                if self.state.tool == DesignTool::Backstitch {
                    if let Some(pt) = self.screen_to_half_grid(local_x, local_y) {
                        self.state.backstitch_start = Some(pt);
                        self.state.backstitch_hover = Some(pt);
                    }
                    return;
                }
                if let Some((cx, cy)) = self.screen_to_cell(local_x, local_y) {
                    self.state.begin_stroke();
                    self.state.paint_cell_with_active_tool(cx, cy);
                }
            }
            AppMode::Stitch => {
                if self.state.stitch_tool == StitchTool::ParkThread {
                    if let Some((cx, cy)) = self.screen_to_cell(local_x, local_y) {
                        self.state.toggle_parked_thread(cx, cy);
                    }
                    return;
                }
                // Check if clicking near a backstitch first (within 0.28 cells)
                let cell_fx = (local_x - self.state.pan_x) / self.state.zoom.max(1.0);
                let cell_fy = (local_y - self.state.pan_y) / self.state.zoom.max(1.0);
                if self.state.try_toggle_nearest_backstitch(cell_fx, cell_fy, 0.25) {
                    return;
                }
                if let Some((cx, cy)) = self.screen_to_cell(local_x, local_y) {
                    self.state.begin_stroke();
                    let next = self.state.project.progress.toggle_completed(cx, cy);
                    self.state.stitch_mark_value = next;
                    if next {
                        self.state.session_stitches_marked =
                            self.state.session_stitches_marked.saturating_add(1);
                    }
                    self.state.dirty = true;
                }
            }
            AppMode::Stash | AppMode::ShoppingList => {}
        }
    }

    pub fn handle_canvas_drag(&mut self, local_x: f32, local_y: f32) {
        let Some((cx, cy)) = self.screen_to_cell(local_x, local_y) else {
            return;
        };
        match self.state.mode {
            AppMode::Design => {
                self.state.paint_cell_with_active_tool(cx, cy);
            }
            AppMode::Stitch => {
                if self.state.stitch_tool == StitchTool::MarkStitch {
                    let was_done = self.state.project.progress.is_completed(cx, cy);
                    if was_done != self.state.stitch_mark_value {
                        self.state
                            .project
                            .progress
                            .set_completed(cx, cy, self.state.stitch_mark_value);
                        if self.state.stitch_mark_value {
                            self.state.session_stitches_marked =
                                self.state.session_stitches_marked.saturating_add(1);
                        }
                        self.state.dirty = true;
                    }
                }
            }
            AppMode::Stash | AppMode::ShoppingList => {}
        }
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;

        // If a text search/hex field is focused, route printable keys there.
        if let Some(target) = self.state.active_text_field {
            let buf = match target {
                TextFieldTarget::HexLookup => &mut self.state.hex_lookup_query,
                TextFieldTarget::StashSearch => &mut self.state.stash_search_query,
            };
            if key == "escape" || key == "enter" {
                self.state.active_text_field = None;
                cx.notify();
                return;
            } else if key == "backspace" {
                buf.pop();
                cx.notify();
                return;
            } else if let Some(ch) = &event.keystroke.key_char {
                if !ctrl {
                    buf.push_str(ch);
                    cx.notify();
                    return;
                }
            }
        }

        if ctrl {
            match key {
                "z" => {
                    if self.state.history.undo(&mut self.state.project) {
                        self.state.invalidate_render_cache();
                    }
                    cx.notify();
                }
                "y" => {
                    if self.state.history.redo(&mut self.state.project) {
                        self.state.invalidate_render_cache();
                    }
                    cx.notify();
                }
                "s" => {
                    self.save_project_async(false, window, cx);
                }
                "o" => {
                    self.open_project_async(cx);
                }
                _ => {}
            }
            return;
        }

        match key {
            "escape" => {
                if self.state.show_close_prompt
                    || self.state.pending_import.is_some()
                    || self.state.open_menu.is_some()
                    || self.state.layer_context_menu.is_some()
                    || self.state.moving_ref_image
                {
                    self.state.show_close_prompt = false;
                    self.state.pending_import = None;
                    self.state.open_menu = None;
                    self.state.layer_context_menu = None;
                    self.state.moving_ref_image = false;
                    cx.notify();
                }
                return;
            }
            "space" => {
                if !self.state.space_held {
                    self.state.space_held = true;
                    cx.notify();
                }
                return;
            }
            "b" => self.state.tool = DesignTool::Pencil,
            "e" => self.state.tool = DesignTool::Eraser,
            "g" => self.state.tool = DesignTool::Fill,
            "i" => self.state.tool = DesignTool::Eyedropper,
            "k" => self.state.tool = DesignTool::Backstitch,
            "p" => {
                if self.state.mode == AppMode::Stitch {
                    self.state.stitch_tool = match self.state.stitch_tool {
                        StitchTool::MarkStitch => StitchTool::ParkThread,
                        StitchTool::ParkThread => StitchTool::MarkStitch,
                    };
                }
            }
            "h" => self.state.highlight_active_color = !self.state.highlight_active_color,
            "=" | "+" => self.state.zoom = (self.state.zoom * 1.15).clamp(4.0, 56.0),
            "-" => self.state.zoom = (self.state.zoom / 1.15).clamp(4.0, 56.0),
            _ => return,
        }
        cx.notify();
    }

    fn handle_key_up(&mut self, event: &KeyUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key.as_str() == "space" {
            self.state.space_held = false;
            self.state.is_panning = false;
            self.state.last_pan_pos = None;
            cx.notify();
        }
    }
}

impl Focusable for ConsuoApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ConsuoApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let desired_title = self.state.window_title();
        if desired_title != self.last_window_title {
            window.set_window_title(&desired_title);
            self.last_window_title = desired_title;
        }

        let body = match self.state.mode {
            AppMode::Design | AppMode::Stitch => div()
                .flex_1()
                .w_full()
                .flex()
                .flex_row()
                .overflow_hidden()
                .child(render_left_tool_rail(self, cx))
                .child(render_stitch_canvas(self, cx))
                .child(render_right_dock(self, cx)),
            AppMode::Stash => div()
                .flex_1()
                .w_full()
                .flex()
                .overflow_hidden()
                .child(render_stash_view(self, cx)),
            AppMode::ShoppingList => div()
                .flex_1()
                .w_full()
                .flex()
                .overflow_hidden()
                .child(render_shopping_list_view(self, cx)),
        };

        let settings_bar = if self.state.canvas_settings_open {
            Some(render_canvas_settings_bar(self, cx))
        } else {
            None
        };
        let dropdown_overlay = self
            .state
            .open_menu
            .map(|menu| render_top_menu_dropdown(self, menu, cx));
        let layer_menu_overlay = self
            .state
            .layer_context_menu
            .map(|(idx, pos)| render_layer_context_menu(self, idx, pos, cx));
        let close_prompt_overlay = if self.state.show_close_prompt {
            Some(render_close_prompt_modal(self, cx))
        } else {
            None
        };
        let recovery_overlay = if self.state.pending_recovery_path.is_some() {
            Some(render_recovery_modal(cx))
        } else {
            None
        };
        let import_overlay = if self.state.pending_import.is_some() {
            Some(render_import_modal(self, cx))
        } else {
            None
        };

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_key_up(cx.listener(Self::handle_key_up))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let mut changed = false;
                if this.state.dragging_dock_splitter {
                    let y = f32::from(event.position.y);
                    if let Some(prev_y) = this.state.last_splitter_y {
                        let dy = prev_y - y;
                        this.state.layers_panel_height =
                            (this.state.layers_panel_height + dy).clamp(96.0, 420.0);
                        this.state.last_splitter_y = Some(y);
                        changed = true;
                    }
                }
                if this.state.dragging_layer_opacity {
                    this.update_layer_opacity_from_position(event.position);
                    changed = true;
                }
                if this.state.dragging_ref_opacity {
                    this.update_ref_opacity_from_position(event.position);
                    changed = true;
                }
                if this.state.dragging_ref_scale {
                    this.update_ref_scale_from_position(event.position);
                    changed = true;
                }
                if this.state.dragging_sv {
                    this.update_sv_from_position(event.position);
                    changed = true;
                }
                if this.state.dragging_hue {
                    this.update_hue_from_position(event.position);
                    changed = true;
                }
                if this.state.dragging_minimap {
                    this.jump_camera_from_minimap(event.position);
                    changed = true;
                }
                if changed {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _, cx| {
                    let was_dragging = this.state.dragging_dock_splitter
                        || this.state.dragging_layer_opacity
                        || this.state.dragging_ref_opacity
                        || this.state.dragging_ref_scale
                        || this.state.dragging_sv
                        || this.state.dragging_hue
                        || this.state.dragging_minimap;
                    if was_dragging {
                        this.state.dragging_dock_splitter = false;
                        this.state.last_splitter_y = None;
                        this.state.dragging_layer_opacity = false;
                        this.state.dragging_ref_opacity = false;
                        this.state.dragging_ref_scale = false;
                        this.state.dragging_sv = false;
                        this.state.dragging_hue = false;
                        this.state.dragging_minimap = false;
                        cx.notify();
                    }
                }),
            )
            .relative()
            .size_full()
            .bg(bg_app())
            .text_color(text_primary())
            .flex()
            .flex_col()
            .child(render_top_bar(self, cx))
            .children(settings_bar)
            .child(body)
            .child(render_status_bar(self))
            .children(dropdown_overlay)
            .children(layer_menu_overlay)
            .children(close_prompt_overlay)
            .children(recovery_overlay)
            .children(import_overlay)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--import-dmc-html") {
        let Some(path_str) = args.get(pos + 1) else {
            eprintln!("Usage: consuo-app --import-dmc-html <path/to/DMC.html>");
            std::process::exit(1);
        };
        let path = std::path::Path::new(path_str);
        match run_dmc_html_import_cli(path) {
            Ok(()) => return,
            Err(err) => {
                eprintln!("Error importing {}: {err:#}", path.display());
                std::process::exit(1);
            }
        }
    }

    Application::new().with_assets(ConsuoAssets).run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1400.0), px(880.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                let app = cx.new(ConsuoApp::new);
                let weak_app = app.downgrade();
                window.on_window_should_close(cx, move |_window, cx| {
                    if let Some(app) = weak_app.upgrade() {
                        let is_dirty = app.read(cx).state.dirty;
                        if is_dirty {
                            app.update(cx, |this, cx| {
                                this.state.show_close_prompt = true;
                                cx.notify();
                            });
                            return false;
                        }
                    }
                    true
                });
                app
            },
        )
        .expect("failed to open Consuo window");
    });
}

fn run_dmc_html_import_cli(path: &std::path::Path) -> anyhow::Result<()> {
    let db_path = consuo_io::StashStore::default_db_path()?;
    let mut store = consuo_io::StashStore::open(&db_path)?;
    let mut stash = store.load_stash()?;
    let report = consuo_io::import_dmc_html_into_stash(path, &mut stash)?;
    store.save_stash(&stash)?;
    println!(
        "Imported {} owned threads (out of {} parsed) from {} into {}",
        report.owned_threads_imported,
        report.total_threads_parsed,
        path.display(),
        db_path.display()
    );
    Ok(())
}
