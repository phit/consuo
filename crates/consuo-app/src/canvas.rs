use consuo_core::HalfGridPoint;
use gpui::prelude::FluentBuilder;
use gpui::{
    App, Bounds, Context, Corners, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels, Point, Rgba, ScrollDelta,
    ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled, TextRun, Window, canvas,
    div, fill, font, point, px, rgb, rgba, size,
};

use crate::ConsuoApp;
use crate::state::{AppMode, CanvasRenderMode, DesignTool};
use crate::theme::{
    accent, bg_panel, border_subtle, contrasting_symbol_color, rgb_bytes_alpha_to_hsla,
    rgb_bytes_to_hsla, text_muted, text_primary,
};

pub fn render_stitch_canvas(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let entity = cx.entity().clone();
    let entity_paint = entity.clone();
    let entity_mini = cx.entity().clone();
    let entity_mini_paint = entity_mini.clone();
    let space_panning = app.state.space_held || app.state.is_panning;
    let moving_ref = app.state.moving_ref_image && app.state.project.reference_image.is_some();
    let show_minimap = app.state.show_minimap;

    div()
        .id("stitch-canvas-container")
        .flex_1()
        .size_full()
        .bg(rgb(0x111216))
        .overflow_hidden()
        .relative()
        .cursor(if space_panning || moving_ref {
            gpui::CursorStyle::OpenHand
        } else {
            gpui::CursorStyle::Arrow
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                this.state.active_text_field = None;
                this.state.open_menu = None;
                if this.state.space_held {
                    this.state.is_panning = true;
                    this.state.last_pan_pos =
                        Some((f32::from(event.position.x), f32::from(event.position.y)));
                    cx.notify();
                    return;
                }
                if this.state.moving_ref_image && this.state.project.reference_image.is_some() {
                    this.state.dragging_ref_pos = true;
                    this.state.last_ref_drag_pos =
                        Some((f32::from(event.position.x), f32::from(event.position.y)));
                    cx.notify();
                    return;
                }
                let Some(origin) = this.last_canvas_origin else {
                    return;
                };
                let local_x = f32::from(event.position.x - origin.x);
                let local_y = f32::from(event.position.y - origin.y);
                this.handle_canvas_left_down(local_x, local_y);
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                this.state.is_panning = true;
                this.state.last_pan_pos =
                    Some((f32::from(event.position.x), f32::from(event.position.y)));
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                this.state.is_panning = true;
                this.state.last_pan_pos =
                    Some((f32::from(event.position.x), f32::from(event.position.y)));
                cx.notify();
            }),
        )
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
            let pos = (f32::from(event.position.x), f32::from(event.position.y));
            if this.state.is_panning {
                if let Some((lx, ly)) = this.state.last_pan_pos {
                    this.state.pan_x += pos.0 - lx;
                    this.state.pan_y += pos.1 - ly;
                    this.state.last_pan_pos = Some(pos);
                    cx.notify();
                }
                return;
            }
            if this.state.dragging_ref_pos {
                if let Some((lx, ly)) = this.state.last_ref_drag_pos {
                    let dx_cells = (pos.0 - lx) / this.state.zoom.max(1.0);
                    let dy_cells = (pos.1 - ly) / this.state.zoom.max(1.0);
                    if let Some(r) = &mut this.state.project.reference_image {
                        r.offset_x += dx_cells;
                        r.offset_y += dy_cells;
                        this.state.dirty = true;
                    }
                    this.state.last_ref_drag_pos = Some(pos);
                    cx.notify();
                }
                return;
            }
            let Some(origin) = this.last_canvas_origin else {
                return;
            };
            let local_x = f32::from(event.position.x - origin.x);
            let local_y = f32::from(event.position.y - origin.y);

            if this.state.mode == AppMode::Design && this.state.tool == DesignTool::Backstitch {
                if this.state.backstitch_start.is_some() {
                    this.state.backstitch_hover = this.screen_to_half_grid(local_x, local_y);
                    cx.notify();
                }
                return;
            }

            if this.state.current_stroke_id.is_some() {
                this.handle_canvas_drag(local_x, local_y);
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                if this.state.mode == AppMode::Design && this.state.tool == DesignTool::Backstitch
                {
                    if let (Some(start), Some(origin)) =
                        (this.state.backstitch_start.take(), this.last_canvas_origin)
                    {
                        let local_x = f32::from(event.position.x - origin.x);
                        let local_y = f32::from(event.position.y - origin.y);
                        if let Some(end) = this.screen_to_half_grid(local_x, local_y) {
                            this.state.commit_backstitch(start, end);
                        }
                    }
                    this.state.backstitch_hover = None;
                }
                this.state.end_stroke();
                cx.notify();
            }),
        )
        .on_mouse_up(
            MouseButton::Right,
            cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                this.state.end_stroke();
                cx.notify();
            }),
        )
        .on_mouse_up(
            MouseButton::Middle,
            cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                this.state.end_stroke();
                cx.notify();
            }),
        )
        .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _window, cx| {
            let dy = match event.delta {
                ScrollDelta::Lines(l) => l.y * 24.0,
                ScrollDelta::Pixels(p) => f32::from(p.y),
            };
            if this.state.moving_ref_image {
                if let Some(r) = &mut this.state.project.reference_image {
                    let factor = if dy > 0.0 { 1.06 } else { 1.0 / 1.06 };
                    r.scale = (r.scale * factor).clamp(0.2, 3.0);
                    this.state.dirty = true;
                    cx.notify();
                    return;
                }
            }
            let factor = if dy > 0.0 { 1.12 } else { 1.0 / 1.12 };
            let old_zoom = this.state.zoom;
            let new_zoom = (old_zoom * factor).clamp(4.0, 56.0);
            if let Some(origin) = this.last_canvas_origin {
                let mx = f32::from(event.position.x - origin.x);
                let my = f32::from(event.position.y - origin.y);
                let world_x = (mx - this.state.pan_x) / old_zoom;
                let world_y = (my - this.state.pan_y) / old_zoom;
                this.state.zoom = new_zoom;
                this.state.pan_x = mx - world_x * new_zoom;
                this.state.pan_y = my - world_y * new_zoom;
            } else {
                this.state.zoom = new_zoom;
            }
            cx.notify();
        }))
        .child(
            canvas(
                move |bounds, _window, cx| {
                    entity.update(cx, |this, _| {
                        this.last_canvas_origin = Some(bounds.origin);
                        this.last_canvas_bounds = Some(bounds);
                    });
                    bounds
                },
                move |bounds: Bounds<Pixels>, _, window: &mut Window, cx| {
                    entity_paint.update(cx, |this, cx| {
                        paint_pattern(this, bounds, window, cx);
                    });
                },
            )
            .size_full(),
        )
        .when(show_minimap, |el| {
            el.child(
                div()
                    .id("canvas-minimap")
                    .absolute()
                    .bottom(px(12.0))
                    .left(px(12.0))
                    .w(px(136.0))
                    .h(px(136.0))
                    .p_1()
                    .rounded_md()
                    .bg(bg_panel())
                    .border_1()
                    .border_color(border_subtle())
                    .shadow_md()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.state.dragging_minimap = true;
                            this.jump_camera_from_minimap(event.position);
                            cx.notify();
                        }),
                    )
                    .child(
                        canvas(
                            move |bounds, _window, cx| {
                                entity_mini.update(cx, |this, _| {
                                    this.last_minimap_bounds = Some(bounds);
                                });
                                bounds
                            },
                            move |bounds: Bounds<Pixels>, _, window: &mut Window, cx| {
                                let app_ref = entity_mini_paint.read(cx);
                                paint_minimap(app_ref, bounds, window);
                            },
                        )
                        .size_full(),
                    ),
            )
        })
        .when(moving_ref, |el| {
            el.child(
                div()
                    .absolute()
                    .top(px(12.0))
                    .left(px(12.0))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(bg_panel())
                    .border_1()
                    .border_color(accent())
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .text_color(text_primary())
                            .child("Positioning Reference Image — drag to move, scroll to scale"),
                    )
                    .child(
                        div()
                            .id("canvas-done-ref-move")
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(accent())
                            .text_xs()
                            .text_color(rgb(0xffffff))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.moving_ref_image = false;
                                cx.notify();
                            }))
                            .child("Done"),
                    ),
            )
        })
}

fn paint_pattern(app: &ConsuoApp, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let st = &app.state;
    let project = &st.project;
    let cell_px = st.zoom;
    let origin_x = f32::from(bounds.origin.x) + st.pan_x;
    let origin_y = f32::from(bounds.origin.y) + st.pan_y;

    let pat_w = project.width as f32 * cell_px;
    let pat_h = project.height as f32 * cell_px;

    // Pre-shape chart symbols once per palette entry for 120 FPS rendering
    let show_symbols = matches!(
        st.render_mode,
        CanvasRenderMode::SymbolsColor | CanvasRenderMode::SymbolsBw
    ) && cell_px >= 9.0;
    let sym_font_size = px((cell_px * 0.64).clamp(7.0, 26.0));
    let ui_font = font("Segoe UI");
    let shaped_symbols: Vec<Option<gpui::ShapedLine>> = if show_symbols {
        project
            .palette
            .iter()
            .map(|entry| {
                let s = SharedString::from(entry.symbol.to_string());
                let sym_col = if st.render_mode == CanvasRenderMode::SymbolsBw {
                    rgb(0x141418).into()
                } else {
                    contrasting_symbol_color(entry.rgb)
                };
                let run = TextRun {
                    len: s.len(),
                    font: ui_font.clone(),
                    color: sym_col,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                Some(
                    window
                        .text_system()
                        .shape_line(s, sym_font_size, &[run], None),
                )
            })
            .collect()
    } else {
        Vec::new()
    };

    // 1. Fabric background quad
    let fabric_color = if st.render_mode == CanvasRenderMode::SymbolsBw {
        rgb(0xffffff).into()
    } else {
        rgb_bytes_to_hsla(project.fabric.color_rgb)
    };
    window.paint_quad(fill(
        Bounds::new(point(px(origin_x), px(origin_y)), size(px(pat_w), px(pat_h))),
        fabric_color,
    ));

    // 1b. Reference image underlay (when behind stitches)
    if let (Some(ref_meta), Some(render_img)) = (&project.reference_image, &st.ref_render_image) {
        if ref_meta.visible && !ref_meta.above_stitches {
            paint_reference_image(
                window,
                render_img.clone(),
                ref_meta,
                st.ref_image_aspect,
                origin_x,
                origin_y,
                pat_w,
                pat_h,
                cell_px,
            );
        }
    }

    // Viewport culling bounds
    let view_left = f32::from(bounds.origin.x);
    let view_top = f32::from(bounds.origin.y);
    let view_right = view_left + f32::from(bounds.size.width);
    let view_bottom = view_top + f32::from(bounds.size.height);

    let min_x = (((view_left - origin_x) / cell_px).floor().max(0.0) as u32).min(project.width);
    let max_x = (((view_right - origin_x) / cell_px).ceil().max(0.0) as u32).min(project.width);
    let min_y = (((view_top - origin_y) / cell_px).floor().max(0.0) as u32).min(project.height);
    let max_y = (((view_bottom - origin_y) / cell_px).ceil().max(0.0) as u32).min(project.height);

    let is_stitch_mode = st.mode == AppMode::Stitch;

    // 2. Visible stitch cells (O(1) lookup from cached flat composite grid)
    let w_usize = project.width as usize;
    for y in min_y..max_y {
        let row_off = y as usize * w_usize;
        for x in min_x..max_x {
            let Some((pal_idx, layer_opacity)) = st
                .cached_composite
                .get(row_off + x as usize)
                .copied()
                .flatten()
            else {
                continue;
            };
            let Some(entry) = project.palette.get(pal_idx as usize) else {
                continue;
            };
            let cx_px = origin_x + x as f32 * cell_px;
            let cy_px = origin_y + y as f32 * cell_px;

            let is_highlighted = st.active_palette_idx == Some(pal_idx);
            let dimmed = st.highlight_active_color && !is_highlighted;
            let completed = is_stitch_mode && project.progress.is_completed(x, y);

            let base_alpha = if completed {
                0.22
            } else if dimmed {
                0.18
            } else {
                1.0
            };
            let alpha = base_alpha * layer_opacity;

            match st.render_mode {
                CanvasRenderMode::PixelArt | CanvasRenderMode::SymbolsColor => {
                    let color = rgb_bytes_alpha_to_hsla(entry.rgb, alpha);
                    window.paint_quad(fill(
                        Bounds::new(point(px(cx_px), px(cy_px)), size(px(cell_px), px(cell_px))),
                        color,
                    ));
                    if st.render_mode == CanvasRenderMode::SymbolsColor && show_symbols {
                        if let Some(Some(shaped)) = shaped_symbols.get(pal_idx as usize) {
                            let tx = cx_px + (cell_px - f32::from(shaped.width)) * 0.5;
                            let ty = cy_px + (cell_px - f32::from(sym_font_size)) * 0.42;
                            let _ = shaped.paint(point(px(tx), px(ty)), px(cell_px), window, cx);
                        }
                    }
                }
                CanvasRenderMode::SymbolsBw => {
                    let shade: Rgba = if is_highlighted && st.highlight_active_color {
                        rgba(0xd9775766)
                    } else if completed {
                        rgba(0x4caf7d44)
                    } else {
                        rgba(0x0000000a)
                    };
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(cx_px + 0.5), px(cy_px + 0.5)),
                            size(px((cell_px - 1.0).max(1.0)), px((cell_px - 1.0).max(1.0))),
                        ),
                        shade,
                    ));
                    if show_symbols {
                        if let Some(Some(shaped)) = shaped_symbols.get(pal_idx as usize) {
                            let tx = cx_px + (cell_px - f32::from(shaped.width)) * 0.5;
                            let ty = cy_px + (cell_px - f32::from(sym_font_size)) * 0.42;
                            let _ = shaped.paint(point(px(tx), px(ty)), px(cell_px), window, cx);
                        }
                    }
                }
                CanvasRenderMode::RealisticStitch => {
                    let stroke_w = (cell_px * 0.24).clamp(1.2, 6.0);
                    let pad = cell_px * 0.14;
                    let col = rgb_bytes_alpha_to_hsla(entry.rgb, alpha);

                    let mut pb = PathBuilder::stroke(px(stroke_w));
                    pb.move_to(point(px(cx_px + pad), px(cy_px + pad)));
                    pb.line_to(point(px(cx_px + cell_px - pad), px(cy_px + cell_px - pad)));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, col);
                    }
                    let mut pb2 = PathBuilder::stroke(px(stroke_w));
                    pb2.move_to(point(px(cx_px + cell_px - pad), px(cy_px + pad)));
                    pb2.line_to(point(px(cx_px + pad), px(cy_px + cell_px - pad)));
                    if let Ok(path) = pb2.build() {
                        window.paint_path(path, col);
                    }
                }
            }

            // Completion indicator in Stitch Mode
            if completed && cell_px >= 8.0 {
                let mut check = PathBuilder::stroke(px((cell_px * 0.12).clamp(1.0, 2.5)));
                check.move_to(point(px(cx_px + cell_px * 0.22), px(cy_px + cell_px * 0.52)));
                check.line_to(point(px(cx_px + cell_px * 0.44), px(cy_px + cell_px * 0.74)));
                check.line_to(point(px(cx_px + cell_px * 0.80), px(cy_px + cell_px * 0.28)));
                if let Ok(path) = check.build() {
                    window.paint_path(path, rgb(0x4caf7d));
                }
            }
        }
    }

    // 3. Minor 1x1 grid lines (when zoom >= 9px)
    if cell_px >= 9.0 {
        let minor = rgba(0x00000028);
        for x in min_x..=max_x {
            let gx = origin_x + x as f32 * cell_px;
            window.paint_quad(fill(
                Bounds::new(point(px(gx), px(origin_y)), size(px(1.0), px(pat_h))),
                minor,
            ));
        }
        for y in min_y..=max_y {
            let gy = origin_y + y as f32 * cell_px;
            window.paint_quad(fill(
                Bounds::new(point(px(origin_x), px(gy)), size(px(pat_w), px(1.0))),
                minor,
            ));
        }
    }

    // 4. Major 10x10 grid lines & coordinate rulers
    let major = rgba(0x11111888);
    let ruler_font_size = px(10.0);
    let mut gx_cell = (min_x / 10) * 10;
    while gx_cell <= max_x {
        let gx = origin_x + gx_cell as f32 * cell_px;
        window.paint_quad(fill(
            Bounds::new(point(px(gx), px(origin_y)), size(px(1.8), px(pat_h))),
            major,
        ));
        if gx_cell > 0 && cell_px >= 4.0 {
            let label = SharedString::from(gx_cell.to_string());
            let run = TextRun {
                len: label.len(),
                font: ui_font.clone(),
                color: text_muted().into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window
                .text_system()
                .shape_line(label, ruler_font_size, &[run], None);
            let _ = shaped.paint(
                point(px(gx - f32::from(shaped.width) * 0.5), px(origin_y - 14.0)),
                px(12.0),
                window,
                cx,
            );
        }
        gx_cell += 10;
    }
    let mut gy_cell = (min_y / 10) * 10;
    while gy_cell <= max_y {
        let gy = origin_y + gy_cell as f32 * cell_px;
        window.paint_quad(fill(
            Bounds::new(point(px(origin_x), px(gy)), size(px(pat_w), px(1.8))),
            major,
        ));
        if gy_cell > 0 && cell_px >= 4.0 {
            let label = SharedString::from(gy_cell.to_string());
            let run = TextRun {
                len: label.len(),
                font: ui_font.clone(),
                color: text_muted().into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window
                .text_system()
                .shape_line(label, ruler_font_size, &[run], None);
            let _ = shaped.paint(
                point(px(origin_x - f32::from(shaped.width) - 5.0), px(gy - 6.0)),
                px(12.0),
                window,
                cx,
            );
        }
        gy_cell += 10;
    }

    // Center crosshair lines
    let center_col = rgba(0xd97757aa);
    let mid_x = origin_x + (project.width as f32 * 0.5) * cell_px;
    let mid_y = origin_y + (project.height as f32 * 0.5) * cell_px;
    window.paint_quad(fill(
        Bounds::new(point(px(mid_x - 0.75), px(origin_y)), size(px(1.5), px(pat_h))),
        center_col,
    ));
    window.paint_quad(fill(
        Bounds::new(point(px(origin_x), px(mid_y - 0.75)), size(px(pat_w), px(1.5))),
        center_col,
    ));

    // 5. Backstitches (vector lines; dimmed in Stitch Mode when completed)
    for bs in project.visible_backstitches() {
        let Some(entry) = project.palette.get(bs.palette_index as usize) else {
            continue;
        };
        let bs_done = is_stitch_mode && project.progress.completed_backstitches.contains(&bs.id);
        let p1 = half_grid_to_screen(bs.start, origin_x, origin_y, cell_px);
        let p2 = half_grid_to_screen(bs.end, origin_x, origin_y, cell_px);
        let width = (cell_px * 0.14 * (bs.strands.max(1) as f32 * 0.65)).clamp(1.5, 5.0);
        let mut pb = PathBuilder::stroke(px(width));
        pb.move_to(p1);
        pb.line_to(p2);
        if let Ok(path) = pb.build() {
            let col = if bs_done {
                rgb_bytes_alpha_to_hsla([76, 175, 125], 0.45)
            } else {
                rgb_bytes_to_hsla(entry.rgb)
            };
            window.paint_path(path, col);
        }
    }

    // 5b. Parked thread pins (in Stitch Mode)
    if is_stitch_mode {
        for pin in &project.progress.parked_threads {
            let Some(entry) = project.palette.get(pin.palette_index as usize) else {
                continue;
            };
            let px_x = origin_x + pin.x as f32 * cell_px;
            let px_y = origin_y + pin.y as f32 * cell_px;
            let pin_sz = (cell_px * 0.44).clamp(5.0, 12.0);
            window.paint_quad(fill(
                Bounds::new(point(px(px_x), px(px_y)), size(px(pin_sz), px(pin_sz))),
                rgb(0xffffff),
            ));
            window.paint_quad(fill(
                Bounds::new(
                    point(px(px_x + 1.5), px(px_y + 1.5)),
                    size(px((pin_sz - 3.0).max(2.0)), px((pin_sz - 3.0).max(2.0))),
                ),
                rgb_bytes_to_hsla(entry.rgb),
            ));
        }
    }

    // Live backstitch drag preview
    if let (Some(start), Some(hover)) = (st.backstitch_start, st.backstitch_hover) {
        let p1 = half_grid_to_screen(start, origin_x, origin_y, cell_px);
        let p2 = half_grid_to_screen(hover, origin_x, origin_y, cell_px);
        let mut pb = PathBuilder::stroke(px(2.5));
        pb.move_to(p1);
        pb.line_to(p2);
        if let Ok(path) = pb.build() {
            window.paint_path(path, rgb(0xd97757));
        }
    }

    // 6. Reference image overlay (when above stitches)
    if let (Some(ref_meta), Some(render_img)) = (&project.reference_image, &st.ref_render_image) {
        if ref_meta.visible && ref_meta.above_stitches {
            paint_reference_image(
                window,
                render_img.clone(),
                ref_meta,
                st.ref_image_aspect,
                origin_x,
                origin_y,
                pat_w,
                pat_h,
                cell_px,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_reference_image(
    window: &mut Window,
    render_img: std::sync::Arc<gpui::RenderImage>,
    ref_meta: &consuo_core::ReferenceImage,
    aspect: f32,
    origin_x: f32,
    origin_y: f32,
    pat_w: f32,
    pat_h: f32,
    cell_px: f32,
) {
    let scale = ref_meta.scale.max(0.1);
    let pat_aspect = if pat_h > 0.0 { pat_w / pat_h } else { 1.0 };
    let (draw_w, draw_h) = if aspect >= pat_aspect {
        let w = pat_w * scale;
        (w, w / aspect.max(0.01))
    } else {
        let h = pat_h * scale;
        (h * aspect, h)
    };
    let draw_x = origin_x + (pat_w - draw_w) * 0.5 + ref_meta.offset_x * cell_px;
    let draw_y = origin_y + (pat_h - draw_h) * 0.5 + ref_meta.offset_y * cell_px;

    let img_bounds = Bounds::new(point(px(draw_x), px(draw_y)), size(px(draw_w), px(draw_h)));
    let _ = window.paint_image(img_bounds, Corners::default(), render_img, 0, false);

    // Subtle frame border so alignment against the grid is easy to see
    let border_col = rgba(0xd97757aa);
    window.paint_quad(fill(
        Bounds::new(point(px(draw_x), px(draw_y)), size(px(draw_w), px(1.5))),
        border_col,
    ));
    window.paint_quad(fill(
        Bounds::new(point(px(draw_x), px(draw_y + draw_h - 1.5)), size(px(draw_w), px(1.5))),
        border_col,
    ));
    window.paint_quad(fill(
        Bounds::new(point(px(draw_x), px(draw_y)), size(px(1.5), px(draw_h))),
        border_col,
    ));
    window.paint_quad(fill(
        Bounds::new(point(px(draw_x + draw_w - 1.5), px(draw_y)), size(px(1.5), px(draw_h))),
        border_col,
    ));
}

fn half_grid_to_screen(
    pt: HalfGridPoint,
    origin_x: f32,
    origin_y: f32,
    cell_px: f32,
) -> Point<Pixels> {
    point(
        px(origin_x + (pt.x as f32 * 0.5) * cell_px),
        px(origin_y + (pt.y as f32 * 0.5) * cell_px),
    )
}

fn paint_minimap(app: &ConsuoApp, bounds: Bounds<Pixels>, window: &mut Window) {
    let st = &app.state;
    let project = &st.project;
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let mw = f32::from(bounds.size.width).max(1.0);
    let mh = f32::from(bounds.size.height).max(1.0);

    // Fabric background
    window.paint_quad(fill(
        Bounds::new(point(px(ox), px(oy)), size(px(mw), px(mh))),
        rgb_bytes_to_hsla(project.fabric.color_rgb),
    ));

    let pw = project.width.max(1);
    let ph = project.height.max(1);
    let step_x = (pw / 80).max(1);
    let step_y = (ph / 80).max(1);
    let cell_w = mw / pw as f32;
    let cell_h = mh / ph as f32;

    let mut y = 0;
    while y < ph {
        let row_off = y as usize * pw as usize;
        let mut x = 0;
        while x < pw {
            if let Some((pal, _)) = st.cached_composite.get(row_off + x as usize).copied().flatten()
            {
                if let Some(entry) = project.palette.get(pal as usize) {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(ox + x as f32 * cell_w), px(oy + y as f32 * cell_h)),
                            size(
                                px((cell_w * step_x as f32).max(1.2)),
                                px((cell_h * step_y as f32).max(1.2)),
                            ),
                        ),
                        rgb_bytes_to_hsla(entry.rgb),
                    ));
                }
            }
            x += step_x;
        }
        y += step_y;
    }

    // Current viewport indicator box
    if let Some(cb) = app.last_canvas_bounds {
        let view_w = f32::from(cb.size.width);
        let view_h = f32::from(cb.size.height);
        let v_x0 = (-st.pan_x / st.zoom).clamp(0.0, pw as f32);
        let v_y0 = (-st.pan_y / st.zoom).clamp(0.0, ph as f32);
        let v_x1 = ((view_w - st.pan_x) / st.zoom).clamp(0.0, pw as f32);
        let v_y1 = ((view_h - st.pan_y) / st.zoom).clamp(0.0, ph as f32);

        let rx = ox + v_x0 * cell_w;
        let ry = oy + v_y0 * cell_h;
        let rw = ((v_x1 - v_x0) * cell_w).max(4.0);
        let rh = ((v_y1 - v_y0) * cell_h).max(4.0);
        let c = accent();

        window.paint_quad(fill(Bounds::new(point(px(rx), px(ry)), size(px(rw), px(1.5))), c));
        window.paint_quad(fill(
            Bounds::new(point(px(rx), px(ry + rh - 1.5)), size(px(rw), px(1.5))),
            c,
        ));
        window.paint_quad(fill(Bounds::new(point(px(rx), px(ry)), size(px(1.5), px(rh))), c));
        window.paint_quad(fill(
            Bounds::new(point(px(rx + rw - 1.5), px(ry)), size(px(1.5), px(rh))),
            c,
        ));
    }
}
