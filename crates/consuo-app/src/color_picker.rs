use consuo_core::{ColorMatcher, MatchFilter, ThreadCatalog, rgb_to_hex};
use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Window,
    canvas, div, fill, point, px, rgb, size,
};

use crate::ConsuoApp;
use crate::icons::{Icon, render_icon};
use crate::state::{PickerTarget, hsv_to_rgb};
use crate::theme::{
    accent, accent_soft, bg_elevated, bg_hover, border_subtle, rgb_bytes_to_hsla, status_missing,
    status_owned, text_muted, text_primary,
};

pub fn render_color_picker(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let st = &app.state;
    let picked_rgb = hsv_to_rgb(st.picker_hue, st.picker_sat, st.picker_val);
    let picked_hex = rgb_to_hex(picked_rgb);

    let catalog = ThreadCatalog::global();
    let matcher = ColorMatcher::new(catalog);
    let filter = if st.picker_owned_only && st.stash.owned_count() > 0 {
        MatchFilter::OwnedOnly {
            stash: &st.stash,
            cotton_only: true,
        }
    } else {
        MatchFilter::StrandedCottonOnly
    };
    let matches = matcher.nearest(picked_rgb, filter, 3);

    let active_pal_label = st
        .active_palette_idx
        .and_then(|i| st.project.palette.get(i as usize))
        .map(|e| format!("DMC {}", e.thread_id.code));

    let entity_sv = cx.entity().clone();
    let entity_sv_paint = entity_sv.clone();
    let entity_hue = cx.entity().clone();
    let entity_hue_paint = entity_hue.clone();

    let sv_square = div()
        .id("rgb-picker-sv")
        .w_full()
        .h(px(110.0))
        .rounded_sm()
        .overflow_hidden()
        .border_1()
        .border_color(border_subtle())
        .cursor_crosshair()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                this.state.active_text_field = None;
                this.state.dragging_sv = true;
                this.update_sv_from_position(event.position);
                cx.notify();
            }),
        )
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
            if this.state.dragging_sv {
                this.update_sv_from_position(event.position);
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                this.state.dragging_sv = false;
                cx.notify();
            }),
        )
        .child(
            canvas(
                move |bounds, _window, cx| {
                    entity_sv.update(cx, |this, _| {
                        this.last_sv_bounds = Some(bounds);
                    });
                    bounds
                },
                move |bounds: Bounds<Pixels>, _, window: &mut Window, cx| {
                    let app_ref = entity_sv_paint.read(cx);
                    paint_sv_square(
                        bounds,
                        app_ref.state.picker_hue,
                        app_ref.state.picker_sat,
                        app_ref.state.picker_val,
                        window,
                    );
                },
            )
            .size_full(),
        );

    let hue_bar = div()
        .id("rgb-picker-hue")
        .w_full()
        .h(px(16.0))
        .rounded_sm()
        .overflow_hidden()
        .border_1()
        .border_color(border_subtle())
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                this.state.active_text_field = None;
                this.state.dragging_hue = true;
                this.update_hue_from_position(event.position);
                cx.notify();
            }),
        )
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
            if this.state.dragging_hue {
                this.update_hue_from_position(event.position);
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                this.state.dragging_hue = false;
                cx.notify();
            }),
        )
        .child(
            canvas(
                move |bounds, _window, cx| {
                    entity_hue.update(cx, |this, _| {
                        this.last_hue_bounds = Some(bounds);
                    });
                    bounds
                },
                move |bounds: Bounds<Pixels>, _, window: &mut Window, cx| {
                    let app_ref = entity_hue_paint.read(cx);
                    paint_hue_bar(bounds, app_ref.state.picker_hue, window);
                },
            )
            .size_full(),
        );

    let mut match_rows = div().flex().flex_col().gap_1();
    for (i, m) in matches.into_iter().enumerate() {
        let tid_add = m.thread.id.clone();
        let tid_swap = m.thread.id.clone();
        let owned = st.stash.is_owned(&m.thread.id);
        let code = m.thread.id.code.clone();
        let name = m.thread.name.clone();
        let de = m.delta_e;
        let col_rgb = m.thread.rgb;

        match_rows = match_rows.child(
            div()
                .id(SharedString::from(format!("picker-dmc-{i}")))
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(bg_elevated())
                .border_1()
                .border_color(border_subtle())
                .hover(|s| s.bg(bg_hover()))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let pal_idx = this.state.project.ensure_palette_thread(tid_add.clone());
                    this.state.active_palette_idx = Some(pal_idx);
                    this.state.status_message = format!("Added {tid_add} to project palette");
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(14.0))
                                .h(px(14.0))
                                .rounded_sm()
                                .bg(rgb_bytes_to_hsla(col_rgb))
                                .border_1()
                                .border_color(rgb(0x000000)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_primary())
                                .child(format!("{code} {name}")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_muted())
                                .child(format!("Δ{de:.1}")),
                        )
                        .child(
                            div()
                                .w(px(7.0))
                                .h(px(7.0))
                                .rounded_full()
                                .bg(if owned { status_owned() } else { status_missing() }),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("picker-swap-{i}")))
                                .p_1()
                                .rounded_sm()
                                .hover(|s| s.bg(accent_soft()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.replace_active_palette_color(tid_swap.clone());
                                    cx.notify();
                                }))
                                .child(render_icon(Icon::ArrowsRightLeft, 12.0, accent())),
                        ),
                ),
        );
    }

    let is_aida_mode = st.picker_target == PickerTarget::AidaColor;

    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .id("picker-mode-dmc")
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .text_xs()
                                .cursor_pointer()
                                .bg(if !is_aida_mode { accent_soft() } else { bg_elevated() })
                                .border_1()
                                .border_color(if !is_aida_mode { accent() } else { border_subtle() })
                                .text_color(if !is_aida_mode { accent() } else { text_muted() })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.picker_target = PickerTarget::DmcMatch;
                                    cx.notify();
                                }))
                                .child("DMC Thread"),
                        )
                        .child(
                            div()
                                .id("picker-mode-aida")
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .text_xs()
                                .cursor_pointer()
                                .bg(if is_aida_mode { accent_soft() } else { bg_elevated() })
                                .border_1()
                                .border_color(if is_aida_mode { accent() } else { border_subtle() })
                                .text_color(if is_aida_mode { accent() } else { text_muted() })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.picker_target = PickerTarget::AidaColor;
                                    cx.notify();
                                }))
                                .child("Aida Fabric"),
                        ),
                )
                .child(if is_aida_mode {
                    div()
                        .id("picker-aida-default")
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .text_xs()
                        .cursor_pointer()
                        .bg(if st.use_default_aida {
                            accent_soft()
                        } else {
                            bg_elevated()
                        })
                        .border_1()
                        .border_color(if st.use_default_aida {
                            accent()
                        } else {
                            border_subtle()
                        })
                        .text_color(if st.use_default_aida {
                            accent()
                        } else {
                            text_muted()
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.toggle_default_aida();
                            cx.notify();
                        }))
                        .child("Default Aida")
                } else {
                    div()
                        .id("picker-owned-toggle")
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .text_xs()
                        .cursor_pointer()
                        .bg(if st.picker_owned_only {
                            accent_soft()
                        } else {
                            bg_elevated()
                        })
                        .border_1()
                        .border_color(if st.picker_owned_only {
                            accent()
                        } else {
                            border_subtle()
                        })
                        .text_color(if st.picker_owned_only {
                            accent()
                        } else {
                            text_muted()
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.picker_owned_only = !this.state.picker_owned_only;
                            cx.notify();
                        }))
                        .child("Owned Only")
                }),
        )
        .child(sv_square)
        .child(hue_bar)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(16.0))
                                .h(px(16.0))
                                .rounded_sm()
                                .bg(rgb_bytes_to_hsla(if is_aida_mode {
                                    st.project.fabric.color_rgb
                                } else {
                                    picked_rgb
                                }))
                                .border_1()
                                .border_color(border_subtle()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_primary())
                                .child(if is_aida_mode {
                                    format!(
                                        "Aida {}",
                                        rgb_to_hex(st.project.fabric.color_rgb)
                                    )
                                } else {
                                    picked_hex
                                }),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(text_muted())
                        .child(if is_aida_mode {
                            "Drag above to tint fabric".to_string()
                        } else {
                            match active_pal_label {
                                Some(lbl) => format!("⇄ replaces {lbl}"),
                                None => "Click to add".to_string(),
                            }
                        }),
                ),
        )
        .child(if is_aida_mode {
            div()
        } else {
            match_rows
        })
}

fn paint_sv_square(bounds: Bounds<Pixels>, hue: f32, sat: f32, val: f32, window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);

    let cols = 20;
    let rows = 16;
    let cw = w / cols as f32;
    let ch = h / rows as f32;

    for r in 0..rows {
        let v = 1.0 - (r as f32 + 0.5) / rows as f32;
        for c in 0..cols {
            let s = (c as f32 + 0.5) / cols as f32;
            let rgb_col = hsv_to_rgb(hue, s, v);
            window.paint_quad(fill(
                Bounds::new(
                    point(px(ox + c as f32 * cw), px(oy + r as f32 * ch)),
                    size(px(cw + 0.8), px(ch + 0.8)),
                ),
                rgb_bytes_to_hsla(rgb_col),
            ));
        }
    }

    // Target indicator at (sat, 1 - val)
    let tx = ox + sat.clamp(0.0, 1.0) * w;
    let ty = oy + (1.0 - val.clamp(0.0, 1.0)) * h;
    window.paint_quad(fill(
        Bounds::new(point(px(tx - 5.0), px(ty - 5.0)), size(px(10.0), px(10.0))),
        rgb(0x000000),
    ));
    window.paint_quad(fill(
        Bounds::new(point(px(tx - 3.5), px(ty - 3.5)), size(px(7.0), px(7.0))),
        rgb(0xffffff),
    ));
}

fn paint_hue_bar(bounds: Bounds<Pixels>, hue: f32, window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);

    let steps = 36;
    let sw = w / steps as f32;
    for i in 0..steps {
        let seg_hue = (i as f32 / steps as f32) * 360.0;
        let col = hsv_to_rgb(seg_hue, 1.0, 1.0);
        window.paint_quad(fill(
            Bounds::new(
                point(px(ox + i as f32 * sw), px(oy)),
                size(px(sw + 0.8), px(h)),
            ),
            rgb_bytes_to_hsla(col),
        ));
    }

    let hx = ox + (hue.clamp(0.0, 360.0) / 360.0) * w;
    window.paint_quad(fill(
        Bounds::new(point(px(hx - 2.5), px(oy)), size(px(5.0), px(h))),
        rgb(0x000000),
    ));
    window.paint_quad(fill(
        Bounds::new(point(px(hx - 1.5), px(oy + 1.0)), size(px(3.0), px(h - 2.0))),
        rgb(0xffffff),
    ));
}
