use consuo_core::HalfGridPoint;
use gpui::prelude::FluentBuilder;
use gpui::{
    Bounds, Context, Corners, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels, Point, Rgba, ScrollDelta,
    ScrollWheelEvent, StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, px,
    rgb, rgba, size,
};

use crate::ConsuoApp;
use crate::state::{AppMode, CanvasRenderMode, DesignTool};
use crate::theme::{
    accent, bg_panel, contrasting_symbol_color, rgb_bytes_alpha_to_hsla, rgb_bytes_to_hsla,
    text_primary,
};

pub fn render_stitch_canvas(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let entity = cx.entity().clone();
    let entity_paint = entity.clone();
    let space_panning = app.state.space_held || app.state.is_panning;
    let moving_ref = app.state.moving_ref_image && app.state.project.reference_image.is_some();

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
                    });
                    bounds
                },
                move |bounds: Bounds<Pixels>, _, window: &mut Window, cx| {
                    let app_ref = entity_paint.read(cx);
                    paint_pattern(app_ref, bounds, window);
                },
            )
            .size_full(),
        )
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

fn paint_pattern(app: &ConsuoApp, bounds: Bounds<Pixels>, window: &mut Window) {
    let st = &app.state;
    let project = &st.project;
    let cell_px = st.zoom;
    let origin_x = f32::from(bounds.origin.x) + st.pan_x;
    let origin_y = f32::from(bounds.origin.y) + st.pan_y;

    let pat_w = project.width as f32 * cell_px;
    let pat_h = project.height as f32 * cell_px;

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

    // 2. Visible stitch cells (respecting layer opacity)
    for y in min_y..max_y {
        for x in min_x..max_x {
            let Some((pal_idx, layer_opacity)) = project.composite_cell_with_opacity(x, y) else {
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
                    // Subtle symbol marker in SymbolsColor when zoomed in
                    if st.render_mode == CanvasRenderMode::SymbolsColor && cell_px >= 10.0 {
                        let dot_size = (cell_px * 0.24).max(2.0);
                        let sym_col = contrasting_symbol_color(entry.rgb);
                        window.paint_quad(fill(
                            Bounds::new(
                                point(
                                    px(cx_px + (cell_px - dot_size) * 0.5),
                                    px(cy_px + (cell_px - dot_size) * 0.5),
                                ),
                                size(px(dot_size), px(dot_size)),
                            ),
                            sym_col,
                        ));
                    }
                }
                CanvasRenderMode::SymbolsBw => {
                    let shade: Rgba = if is_highlighted && st.highlight_active_color {
                        rgba(0xd9775766)
                    } else if completed {
                        rgba(0x4caf7d44)
                    } else {
                        rgba(0x00000014)
                    };
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(cx_px + 1.0), px(cy_px + 1.0)),
                            size(px((cell_px - 2.0).max(1.0)), px((cell_px - 2.0).max(1.0))),
                        ),
                        shade,
                    ));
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

    // 4. Major 10x10 grid lines
    let major = rgba(0x11111888);
    let mut gx_cell = (min_x / 10) * 10;
    while gx_cell <= max_x {
        let gx = origin_x + gx_cell as f32 * cell_px;
        window.paint_quad(fill(
            Bounds::new(point(px(gx), px(origin_y)), size(px(1.8), px(pat_h))),
            major,
        ));
        gx_cell += 10;
    }
    let mut gy_cell = (min_y / 10) * 10;
    while gy_cell <= max_y {
        let gy = origin_y + gy_cell as f32 * cell_px;
        window.paint_quad(fill(
            Bounds::new(point(px(origin_x), px(gy)), size(px(pat_w), px(1.8))),
            major,
        ));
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

    // 5. Backstitches (vector lines)
    for bs in project.visible_backstitches() {
        let Some(entry) = project.palette.get(bs.palette_index as usize) else {
            continue;
        };
        let p1 = half_grid_to_screen(bs.start, origin_x, origin_y, cell_px);
        let p2 = half_grid_to_screen(bs.end, origin_x, origin_y, cell_px);
        let width = (cell_px * 0.14 * (bs.strands.max(1) as f32 * 0.65)).clamp(1.5, 5.0);
        let mut pb = PathBuilder::stroke(px(width));
        pb.move_to(p1);
        pb.line_to(p2);
        if let Ok(path) = pb.build() {
            window.paint_path(path, rgb_bytes_to_hsla(entry.rgb));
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
