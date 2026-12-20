use consuo_core::{
    ColorMatcher, DmcLine, MatchFilter, ProjectEstimate, ShoppingList, StockStatus, SymmetryMode,
    ThreadCatalog, parse_hex_rgb,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, px, rgb,
};

use crate::ConsuoApp;
use crate::state::{AppMode, DesignTool, StashSort, TextFieldTarget};
use crate::theme::{
    accent, accent_soft, bg_app, bg_elevated, bg_hover, bg_panel, border_subtle, rgb_bytes_to_hsla,
    status_low, status_missing, status_owned, text_muted, text_primary,
};

pub fn render_top_bar(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let st = &app.state;
    let est = ProjectEstimate::compute(&st.project);
    let owned_count = st.stash.owned_count();

    div()
        .h(px(46.0))
        .w_full()
        .bg(bg_panel())
        .border_b_1()
        .border_color(border_subtle())
        .px_3()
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
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(accent())
                        .mr_2()
                        .child("CONSUO"),
                )
                .child(mode_tab("Design Studio", AppMode::Design, st.mode, cx))
                .child(mode_tab("Stitch Mode", AppMode::Stitch, st.mode, cx))
                .child(mode_tab(
                    format!("Thread Stash ({owned_count})"),
                    AppMode::Stash,
                    st.mode,
                    cx,
                ))
                .child(mode_tab(
                    "Shopping List",
                    AppMode::ShoppingList,
                    st.mode,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(text_muted())
                        .mr_2()
                        .child(format!(
                            "{}×{} ({}ct • {:.1}×{:.1} cm)",
                            st.project.width,
                            st.project.height,
                            st.project.fabric.count,
                            est.fabric.finished_width_cm,
                            est.fabric.finished_height_cm
                        )),
                )
                .child(action_btn("Open", cx.listener(|this, _, _, cx| {
                    this.state.open_project_dialog();
                    cx.notify();
                })))
                .child(action_btn("Save", cx.listener(|this, _, _, cx| {
                    this.state.save_project_dialog();
                    cx.notify();
                })))
                .child(action_btn("Import PNG", cx.listener(|this, _, _, cx| {
                    this.state.import_png_dialog();
                    cx.notify();
                })))
                .child(action_btn("Import OXS", cx.listener(|this, _, _, cx| {
                    this.state.import_oxs_dialog();
                    cx.notify();
                })))
                .child(action_btn("Export OXS", cx.listener(|this, _, _, cx| {
                    this.state.export_oxs_dialog();
                    cx.notify();
                })))
                .child(action_btn(
                    st.render_mode.label(),
                    cx.listener(|this, _, _, cx| {
                        this.state.render_mode = this.state.render_mode.next();
                        cx.notify();
                    }),
                )),
        )
}

fn mode_tab(
    label: impl Into<SharedString>,
    target: AppMode,
    current: AppMode,
    cx: &mut Context<ConsuoApp>,
) -> impl IntoElement {
    let active = current == target;
    let label: SharedString = label.into();
    div()
        .id(SharedString::from(format!("mode-tab-{target:?}")))
        .px_3()
        .py_1()
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .bg(if active { accent_soft() } else { bg_panel() })
        .text_color(if active { accent() } else { text_primary() })
        .hover(|s| s.bg(bg_hover()))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.mode = target;
            if target == AppMode::Stitch {
                this.state.highlight_active_color = true;
            }
            cx.notify();
        }))
        .child(label)
}

fn action_btn(
    label: impl Into<SharedString>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let label: SharedString = label.into();
    div()
        .id(SharedString::from(format!("btn-{label}")))
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(bg_elevated())
        .border_1()
        .border_color(border_subtle())
        .text_xs()
        .text_color(text_primary())
        .cursor_pointer()
        .hover(|s| s.bg(bg_hover()))
        .on_click(on_click)
        .child(label)
}

pub fn render_left_tool_rail(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let st = &app.state;
    let is_stitch = st.mode == AppMode::Stitch;

    let mut rail = div()
        .w(px(148.0))
        .h_full()
        .bg(bg_panel())
        .border_r_1()
        .border_color(border_subtle())
        .p_2()
        .flex()
        .flex_col()
        .gap_2();

    if is_stitch {
        let (done, total) = st.project.progress.completion_summary(&st.project);
        let pct = if total > 0 {
            (done as f32 / total as f32) * 100.0
        } else {
            0.0
        };
        rail = rail
            .child(section_title("STITCH MODE"))
            .child(
                div()
                    .p_2()
                    .rounded_md()
                    .bg(bg_elevated())
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(status_owned())
                            .child(format!("{pct:.1}%")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(text_muted())
                            .child(format!("{done} / {total} stitches")),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(text_muted())
                    .child("Pattern is locked. Click or drag stitches to mark them complete."),
            )
            .child(toggle_pill(
                "Isolate Color (H)",
                st.highlight_active_color,
                cx.listener(|this, _, _, cx| {
                    this.state.highlight_active_color = !this.state.highlight_active_color;
                    cx.notify();
                }),
            ));
    } else {
        rail = rail.child(section_title("TOOLS"));
        for tool in [
            DesignTool::Pencil,
            DesignTool::Eraser,
            DesignTool::Fill,
            DesignTool::Eyedropper,
            DesignTool::Backstitch,
        ] {
            let active = st.tool == tool;
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("tool-{tool:?}")))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .text_xs()
                    .cursor_pointer()
                    .bg(if active { accent_soft() } else { bg_elevated() })
                    .text_color(if active { accent() } else { text_primary() })
                    .hover(|s| s.bg(bg_hover()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.tool = tool;
                        cx.notify();
                    }))
                    .child(tool.label()),
            );
        }

        rail = rail
            .child(section_title("SYMMETRY"))
            .child(toggle_pill(
                match st.symmetry {
                    SymmetryMode::None => "Symmetry: Off",
                    SymmetryMode::Horizontal => "Symmetry: Horiz",
                    SymmetryMode::Vertical => "Symmetry: Vert",
                    SymmetryMode::Quad => "Symmetry: 4-Way",
                },
                st.symmetry != SymmetryMode::None,
                cx.listener(|this, _, _, cx| {
                    this.state.symmetry = match this.state.symmetry {
                        SymmetryMode::None => SymmetryMode::Horizontal,
                        SymmetryMode::Horizontal => SymmetryMode::Vertical,
                        SymmetryMode::Vertical => SymmetryMode::Quad,
                        SymmetryMode::Quad => SymmetryMode::None,
                    };
                    cx.notify();
                }),
            ))
            .child(toggle_pill(
                "Isolate Color (H)",
                st.highlight_active_color,
                cx.listener(|this, _, _, cx| {
                    this.state.highlight_active_color = !this.state.highlight_active_color;
                    cx.notify();
                }),
            ))
            .child(section_title("HISTORY"))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(action_btn("Undo", cx.listener(|this, _, _, cx| {
                        this.state.history.undo(&mut this.state.project);
                        cx.notify();
                    })))
                    .child(action_btn("Redo", cx.listener(|this, _, _, cx| {
                        this.state.history.redo(&mut this.state.project);
                        cx.notify();
                    }))),
            );
    }

    rail
}

pub fn render_right_dock(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let st = &app.state;
    let est = ProjectEstimate::compute(&st.project);
    let hex_focused = st.active_text_field == Some(TextFieldTarget::HexLookup);

    // Compute live DMC matches from hex_lookup_query
    let catalog = ThreadCatalog::global();
    let matcher = ColorMatcher::new(catalog);
    let lookup_matches: Vec<(consuo_core::ThreadId, String, [u8; 3], Option<f32>)> =
        if let Some(rgb_val) = parse_hex_rgb(&st.hex_lookup_query) {
            let filter = if st.stash_owned_only && st.stash.owned_count() > 0 {
                MatchFilter::OwnedOnly {
                    stash: &st.stash,
                    cotton_only: true,
                }
            } else {
                MatchFilter::StrandedCottonOnly
            };
            matcher
                .nearest(rgb_val, filter, 5)
                .into_iter()
                .map(|m| (m.thread.id.clone(), m.thread.name.clone(), m.thread.rgb, Some(m.delta_e)))
                .collect()
        } else if !st.hex_lookup_query.trim().is_empty() {
            catalog
                .search(&st.hex_lookup_query, None)
                .into_iter()
                .take(5)
                .map(|c| (c.id.clone(), c.name.clone(), c.rgb, None))
                .collect()
        } else {
            Vec::new()
        };

    let mut palette_list = div().flex().flex_col().gap_1().overflow_hidden();
    for (idx, entry) in st.project.palette.iter().enumerate() {
        let selected = st.active_palette_idx == Some(idx as u16);
        let owned = st.stash.is_owned(&entry.thread_id);
        let count = est.per_color.get(idx).map_or(0, |c| c.full_stitches);
        let skeins = est.per_color.get(idx).map_or(0, |c| c.skeins_needed);

        palette_list = palette_list.child(
            div()
                .id(SharedString::from(format!("pal-item-{idx}")))
                .px_2()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .bg(if selected { accent_soft() } else { bg_elevated() })
                .border_1()
                .border_color(if selected { accent() } else { border_subtle() })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.active_palette_idx = Some(idx as u16);
                    cx.notify();
                }))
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
                                .bg(rgb_bytes_to_hsla(entry.rgb))
                                .border_1()
                                .border_color(rgb(0x000000)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_primary())
                                .child(format!("{} {}", entry.symbol, entry.thread_id.code)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_muted())
                                .child(format!("{count}st/{skeins}sk")),
                        )
                        .child(
                            div()
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded_full()
                                .bg(if owned { status_owned() } else { status_missing() }),
                        ),
                ),
        );
    }

    // Layers section (Photoshop-style stack: reorder, duplicate, delete, merge, lock, opacity)
    let active_layer_idx = st.project.active_layer;
    let layer_count = st.project.layers.len();
    let mut layers_box = div().flex().flex_col().gap_1();
    for (idx, layer) in st.project.layers.iter().enumerate().rev() {
        let active = active_layer_idx == idx;
        let op_pct = (layer.opacity * 100.0).round() as u32;
        layers_box = layers_box.child(
            div()
                .id(SharedString::from(format!("layer-row-{idx}")))
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(if active { accent_soft() } else { bg_elevated() })
                .border_1()
                .border_color(if active { accent() } else { border_subtle() })
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.project.active_layer = idx;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_primary())
                                .child(layer.name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_muted())
                                .child(format!("{op_pct}%")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .id(SharedString::from(format!("layer-lock-{idx}")))
                                .px_1()
                                .text_xs()
                                .text_color(if layer.locked {
                                    status_low()
                                } else {
                                    text_muted()
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(l) = this.state.project.layers.get_mut(idx) {
                                        l.locked = !l.locked;
                                    }
                                    cx.notify();
                                }))
                                .child(if layer.locked { "Lock" } else { "Open" }),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("layer-vis-{idx}")))
                                .px_1()
                                .text_xs()
                                .text_color(if layer.visible {
                                    status_owned()
                                } else {
                                    text_muted()
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(l) = this.state.project.layers.get_mut(idx) {
                                        l.visible = !l.visible;
                                    }
                                    cx.notify();
                                }))
                                .child(if layer.visible { "Show" } else { "Hide" }),
                        ),
                ),
        );
    }

    // Reference Image Underlay / Tracing Overlay section
    let ref_section = if let Some(ref_img) = &st.project.reference_image {
        let op_pct = (ref_img.opacity * 100.0).round() as u32;
        let sc_pct = (ref_img.scale * 100.0).round() as u32;
        div()
            .p_2()
            .rounded_sm()
            .bg(bg_elevated())
            .border_1()
            .border_color(border_subtle())
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(text_primary())
                            .child(ref_img.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(action_btn(
                                if ref_img.visible { "Show" } else { "Hide" },
                                cx.listener(|this, _, _, cx| {
                                    if let Some(r) = &mut this.state.project.reference_image {
                                        r.visible = !r.visible;
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(action_btn(
                                if ref_img.above_stitches { "Over" } else { "Under" },
                                cx.listener(|this, _, _, cx| {
                                    if let Some(r) = &mut this.state.project.reference_image {
                                        r.above_stitches = !r.above_stitches;
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(action_btn("×", cx.listener(|this, _, _, cx| {
                                this.state.project.reference_image = None;
                                this.state.ref_render_image = None;
                                cx.notify();
                            }))),
                    ),
            )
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
                            .child(div().text_xs().text_color(text_muted()).child(format!("Op {op_pct}%")))
                            .child(action_btn("Op-", cx.listener(|this, _, _, cx| {
                                if let Some(r) = &mut this.state.project.reference_image {
                                    r.opacity = (r.opacity - 0.1).clamp(0.05, 1.0);
                                }
                                this.state.rebuild_reference_render_image();
                                cx.notify();
                            })))
                            .child(action_btn("Op+", cx.listener(|this, _, _, cx| {
                                if let Some(r) = &mut this.state.project.reference_image {
                                    r.opacity = (r.opacity + 0.1).clamp(0.05, 1.0);
                                }
                                this.state.rebuild_reference_render_image();
                                cx.notify();
                            }))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(div().text_xs().text_color(text_muted()).child(format!("{sc_pct}%")))
                            .child(action_btn("Sz-", cx.listener(|this, _, _, cx| {
                                if let Some(r) = &mut this.state.project.reference_image {
                                    r.scale = (r.scale - 0.1).clamp(0.2, 3.0);
                                }
                                cx.notify();
                            })))
                            .child(action_btn("Sz+", cx.listener(|this, _, _, cx| {
                                if let Some(r) = &mut this.state.project.reference_image {
                                    r.scale = (r.scale + 0.1).clamp(0.2, 3.0);
                                }
                                cx.notify();
                            }))),
                    ),
            )
    } else {
        div()
            .text_xs()
            .text_color(text_muted())
            .child("No reference image loaded (click + Ref Image to trace over a photo/sketch).")
    };

    let mut lookup_results = div().flex().flex_col().gap_1();
    for (i, (tid, name, col_rgb, de)) in lookup_matches.into_iter().enumerate() {
        let tid_add = tid.clone();
        let label = match de {
            Some(d) => format!("{} {} (ΔE {:.1})", tid.code, name, d),
            None => format!("{} {}", tid.code, name),
        };
        lookup_results = lookup_results.child(
            div()
                .id(SharedString::from(format!("lookup-match-{i}")))
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(bg_elevated())
                .hover(|s| s.bg(bg_hover()))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_2()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let pal_idx = this.state.project.ensure_palette_thread(tid_add.clone());
                    this.state.active_palette_idx = Some(pal_idx);
                    this.state.status_message = format!("Added {tid_add} to project palette");
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded_sm()
                        .bg(rgb_bytes_to_hsla(col_rgb)),
                )
                .child(div().text_xs().text_color(text_primary()).child(label)),
        );
    }

    div()
        .w(px(290.0))
        .h_full()
        .bg(bg_panel())
        .border_l_1()
        .border_color(border_subtle())
        .p_3()
        .flex()
        .flex_col()
        .gap_3()
        .child(section_title("DMC / HEX MATCHER (CLICK TO ADD)"))
        .child(
            div()
                .id("hex-lookup-input")
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(bg_app())
                .border_1()
                .border_color(if hex_focused { accent() } else { border_subtle() })
                .text_xs()
                .text_color(if st.hex_lookup_query.is_empty() {
                    text_muted()
                } else {
                    text_primary()
                })
                .cursor_text()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.active_text_field = Some(TextFieldTarget::HexLookup);
                    cx.notify();
                }))
                .child(if st.hex_lookup_query.is_empty() {
                    "Type #RRGGBB, DMC code, or name...".to_string()
                } else {
                    format!("{}{}", st.hex_lookup_query, if hex_focused { "|" } else { "" })
                }),
        )
        .child(lookup_results)
        .child(section_title(format!(
            "PROJECT PALETTE ({})",
            st.project.palette.len()
        )))
        .child(palette_list)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_title(format!("LAYERS ({layer_count})")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(action_btn("+ Layer", cx.listener(|this, _, _, cx| {
                            let n = this.state.project.layers.len() + 1;
                            this.state.project.add_layer(format!("Layer {n}"));
                            cx.notify();
                        })))
                        .child(action_btn("+ Ref Image", cx.listener(|this, _, _, cx| {
                            this.state.load_reference_image_dialog();
                            cx.notify();
                        }))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(action_btn("↑", cx.listener(|this, _, _, cx| {
                    let idx = this.state.project.active_layer;
                    this.state.project.move_layer_up(idx);
                    cx.notify();
                })))
                .child(action_btn("↓", cx.listener(|this, _, _, cx| {
                    let idx = this.state.project.active_layer;
                    this.state.project.move_layer_down(idx);
                    cx.notify();
                })))
                .child(action_btn("Dup", cx.listener(|this, _, _, cx| {
                    let idx = this.state.project.active_layer;
                    this.state.project.duplicate_layer(idx);
                    cx.notify();
                })))
                .child(action_btn("Merge", cx.listener(|this, _, _, cx| {
                    let idx = this.state.project.active_layer;
                    this.state.project.merge_layer_down(idx);
                    cx.notify();
                })))
                .child(action_btn("L-", cx.listener(|this, _, _, cx| {
                    let idx = this.state.project.active_layer;
                    if let Some(l) = this.state.project.layers.get_mut(idx) {
                        l.opacity = (l.opacity - 0.25).clamp(0.25, 1.0);
                    }
                    cx.notify();
                })))
                .child(action_btn("L+", cx.listener(|this, _, _, cx| {
                    let idx = this.state.project.active_layer;
                    if let Some(l) = this.state.project.layers.get_mut(idx) {
                        l.opacity = (l.opacity + 0.25).clamp(0.25, 1.0);
                    }
                    cx.notify();
                })))
                .child(action_btn("Del", cx.listener(|this, _, _, cx| {
                    let idx = this.state.project.active_layer;
                    this.state.project.delete_layer(idx);
                    cx.notify();
                }))),
        )
        .child(layers_box)
        .child(section_title("REFERENCE UNDERLAY"))
        .child(ref_section)
}

pub fn render_stash_view(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let st = &app.state;
    let catalog = ThreadCatalog::global();
    let search_focused = st.active_text_field == Some(TextFieldTarget::StashSearch);

    let mut filtered: Vec<_> = catalog
        .search(&st.stash_search_query, st.stash_line_filter)
        .into_iter()
        .filter(|c| !st.stash_owned_only || st.stash.is_owned(&c.id))
        .collect();

    match st.stash_sort {
        StashSort::ColorCard => {
            filtered.sort_by_key(|c| (c.color_card_column.unwrap_or(99), c.id.code.clone()));
        }
        StashSort::DmcCode => {
            filtered.sort_by(|a, b| a.id.code.cmp(&b.id.code));
        }
    }

    let total_shown = filtered.len();
    let mut rows = div().flex().flex_col().gap_1().flex_1().overflow_hidden();
    for (i, thread) in filtered.into_iter().take(40).enumerate() {
        let skeins = st.stash.full_skeins(&thread.id);
        let tid_minus = thread.id.clone();
        let tid_plus = thread.id.clone();
        let tid_use = thread.id.clone();

        rows = rows.child(
            div()
                .id(SharedString::from(format!("stash-row-{i}")))
                .px_3()
                .py_1()
                .rounded_sm()
                .bg(bg_panel())
                .border_1()
                .border_color(border_subtle())
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .w(px(20.0))
                                .h(px(20.0))
                                .rounded_sm()
                                .bg(rgb_bytes_to_hsla(thread.rgb))
                                .border_1()
                                .border_color(rgb(0x000000)),
                        )
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(text_primary())
                                .child(format!("{}", thread.id)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_muted())
                                .child(thread.name.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(if skeins > 0 {
                                    status_owned()
                                } else {
                                    text_muted()
                                })
                                .child(format!("{skeins} skeins")),
                        )
                        .child(action_btn("-", cx.listener(move |this, _, _, cx| {
                            this.state.adjust_stash(&tid_minus, -1);
                            cx.notify();
                        })))
                        .child(action_btn("+", cx.listener(move |this, _, _, cx| {
                            this.state.adjust_stash(&tid_plus, 1);
                            cx.notify();
                        })))
                        .child(action_btn("+ Palette", cx.listener(move |this, _, _, cx| {
                            let idx = this.state.project.ensure_palette_thread(tid_use.clone());
                            this.state.active_palette_idx = Some(idx);
                            this.state.status_message = format!("Added {tid_use} to project");
                            cx.notify();
                        }))),
                ),
        );
    }

    let mut line_pills = div().flex().items_center().gap_1().child(toggle_pill(
        "All Lines",
        st.stash_line_filter.is_none(),
        cx.listener(|this, _, _, cx| {
            this.state.stash_line_filter = None;
            cx.notify();
        }),
    ));
    for line in DmcLine::ALL {
        line_pills = line_pills.child(toggle_pill(
            line.short_label(),
            st.stash_line_filter == Some(line),
            cx.listener(move |this, _, _, cx| {
                this.state.stash_line_filter = Some(line);
                cx.notify();
            }),
        ));
    }

    div()
        .flex_1()
        .size_full()
        .bg(bg_app())
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .id("stash-search-input")
                                .w(px(280.0))
                                .px_3()
                                .py_1()
                                .rounded_sm()
                                .bg(bg_panel())
                                .border_1()
                                .border_color(if search_focused {
                                    accent()
                                } else {
                                    border_subtle()
                                })
                                .text_xs()
                                .text_color(if st.stash_search_query.is_empty() {
                                    text_muted()
                                } else {
                                    text_primary()
                                })
                                .cursor_text()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.active_text_field = Some(TextFieldTarget::StashSearch);
                                    cx.notify();
                                }))
                                .child(if st.stash_search_query.is_empty() {
                                    "Search DMC code or name...".to_string()
                                } else {
                                    format!(
                                        "{}{}",
                                        st.stash_search_query,
                                        if search_focused { "|" } else { "" }
                                    )
                                }),
                        )
                        .child(toggle_pill(
                            "Owned Only",
                            st.stash_owned_only,
                            cx.listener(|this, _, _, cx| {
                                this.state.stash_owned_only = !this.state.stash_owned_only;
                                cx.notify();
                            }),
                        ))
                        .child(action_btn(
                            match st.stash_sort {
                                StashSort::ColorCard => "Sort: Color Card",
                                StashSort::DmcCode => "Sort: DMC Code",
                            },
                            cx.listener(|this, _, _, cx| {
                                this.state.stash_sort = match this.state.stash_sort {
                                    StashSort::ColorCard => StashSort::DmcCode,
                                    StashSort::DmcCode => StashSort::ColorCard,
                                };
                                cx.notify();
                            }),
                        )),
                )
                .child(action_btn(
                    "Import DMC.html",
                    cx.listener(|this, _, _, cx| {
                        this.state.import_dmc_html_dialog();
                        cx.notify();
                    }),
                )),
        )
        .child(line_pills)
        .child(
            div()
                .text_xs()
                .text_color(text_muted())
                .child(format!("Showing first 40 of {total_shown} matching threads (type to filter)")),
        )
        .child(rows)
}

pub fn render_shopping_list_view(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let st = &app.state;
    let catalog = ThreadCatalog::global();
    let list = ShoppingList::from_projects(&[&st.project], &st.stash);

    let mut rows = div().flex().flex_col().gap_1();
    if list.items.is_empty() {
        rows = rows.child(
            div()
                .p_4()
                .text_sm()
                .text_color(text_muted())
                .child("No stitches in the current project yet. Draw or import a pattern to compute required skeins!"),
        );
    } else {
        for (i, item) in list.items.iter().enumerate() {
            let color = catalog.get(&item.thread_id);
            let swatch = color.map_or([128, 128, 128], |c| c.rgb);
            let name = color.map_or("", |c| c.name.as_str());
            let (badge_text, badge_col) = match item.status {
                StockStatus::Owned => ("Owned", status_owned()),
                StockStatus::Low => ("Low", status_low()),
                StockStatus::Missing => ("Missing", status_missing()),
            };
            let tid_buy = item.thread_id.clone();
            let buy_qty = item.to_buy_skeins as i32;

            rows = rows.child(
                div()
                    .id(SharedString::from(format!("shop-row-{i}")))
                    .px_3()
                    .py_2()
                    .rounded_sm()
                    .bg(bg_panel())
                    .border_1()
                    .border_color(border_subtle())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded_sm()
                                    .bg(rgb_bytes_to_hsla(swatch)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(text_primary())
                                    .child(format!("{} — {}", item.thread_id, name)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(div().text_xs().text_color(text_muted()).child(format!(
                                "Need {} • Own {} • Buy {}",
                                item.needed_skeins, item.owned_skeins, item.to_buy_skeins
                            )))
                            .child(div().text_xs().text_color(badge_col).child(badge_text))
                            .when(item.to_buy_skeins > 0, |el| {
                                el.child(action_btn(
                                    "Mark Bought",
                                    cx.listener(move |this, _, _, cx| {
                                        this.state.adjust_stash(&tid_buy, buy_qty);
                                        cx.notify();
                                    }),
                                ))
                            }),
                    ),
            );
        }
    }

    div()
        .flex_1()
        .size_full()
        .bg(bg_app())
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_base()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(text_primary())
                .child(format!("Shopping List — {}", st.project.title)),
        )
        .child(rows)
}

pub fn render_status_bar(app: &ConsuoApp) -> impl IntoElement {
    let st = &app.state;
    div()
        .h(px(26.0))
        .w_full()
        .bg(bg_panel())
        .border_t_1()
        .border_color(border_subtle())
        .px_3()
        .flex()
        .items_center()
        .justify_between()
        .text_xs()
        .text_color(text_muted())
        .child(st.status_message.clone())
        .child(format!(
            "Zoom: {:.0}px/cell • Scroll to zoom • Right-drag to pan",
            st.zoom
        ))
}

fn section_title(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .text_xs()
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(text_muted())
        .child(text.into())
}

fn toggle_pill(
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let label: SharedString = label.into();
    div()
        .id(SharedString::from(format!("toggle-{label}")))
        .px_2()
        .py_1()
        .rounded_sm()
        .text_xs()
        .cursor_pointer()
        .bg(if active { accent_soft() } else { bg_elevated() })
        .border_1()
        .border_color(if active { accent() } else { border_subtle() })
        .text_color(if active { accent() } else { text_primary() })
        .hover(|s| s.bg(bg_hover()))
        .on_click(on_click)
        .child(label)
}
