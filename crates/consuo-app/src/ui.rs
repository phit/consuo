use consuo_core::{
    ColorMatcher, DmcLine, MatchFilter, ShoppingList, StockStatus, SymmetryMode, ThreadCatalog,
    parse_hex_rgb,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, fill, point, px, rgb, size,
};

use crate::ConsuoApp;
use crate::color_picker::render_color_picker;
use crate::icons::{Icon, render_icon};
use crate::state::{
    AppMode, CanvasRenderMode, DesignTool, StashSort, StitchTool, TextFieldTarget, TopMenu,
};
use crate::theme::{
    accent, accent_soft, bg_app, bg_elevated, bg_hover, bg_panel, border_subtle, rgb_bytes_to_hsla,
    status_low, status_missing, status_owned, text_muted, text_primary,
};

pub fn render_top_bar(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let st = &app.state;
    let est = &st.cached_estimate;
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
                        .child(if st.dirty { "CONSUO •" } else { "CONSUO" }),
                )
                .child(mode_tab(
                    Icon::PaintBrush,
                    "Design",
                    AppMode::Design,
                    st.mode,
                    cx,
                ))
                .child(mode_tab(
                    Icon::CheckCircle,
                    "Stitch",
                    AppMode::Stitch,
                    st.mode,
                    cx,
                ))
                .child(mode_tab(
                    Icon::Swatch,
                    format!("Stash ({owned_count})"),
                    AppMode::Stash,
                    st.mode,
                    cx,
                ))
                .child(mode_tab(
                    Icon::ShoppingBag,
                    "Shop",
                    AppMode::ShoppingList,
                    st.mode,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .id("top-canvas-settings-btn")
                        .px_2()
                        .py_1()
                        .mr_2()
                        .rounded_sm()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap_2()
                        .bg(if st.canvas_settings_open {
                            accent_soft()
                        } else {
                            bg_elevated()
                        })
                        .border_1()
                        .border_color(if st.canvas_settings_open {
                            accent()
                        } else {
                            border_subtle()
                        })
                        .hover(|s| s.bg(bg_hover()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.canvas_settings_open = !this.state.canvas_settings_open;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w(px(12.0))
                                .h(px(12.0))
                                .rounded_sm()
                                .bg(rgb_bytes_to_hsla(st.project.fabric.color_rgb))
                                .border_1()
                                .border_color(rgb(0x000000)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(if st.canvas_settings_open {
                                    accent()
                                } else {
                                    text_primary()
                                })
                                .child(format!(
                                    "{}×{} • {}ct • {:.1}×{:.1} cm",
                                    st.project.width,
                                    st.project.height,
                                    st.project.fabric.count,
                                    est.fabric.finished_width_cm,
                                    est.fabric.finished_height_cm
                                )),
                        ),
                )
                .child(menu_trigger_btn(
                    "top-menu-file",
                    Icon::FolderOpen,
                    "File ▾",
                    st.open_menu == Some(TopMenu::File),
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = if this.state.open_menu == Some(TopMenu::File) {
                            None
                        } else {
                            Some(TopMenu::File)
                        };
                        cx.notify();
                    }),
                ))
                .child(menu_trigger_btn(
                    "top-menu-view",
                    Icon::Squares2x2,
                    format!("View: {} ▾", st.render_mode.label()),
                    st.open_menu == Some(TopMenu::View),
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = if this.state.open_menu == Some(TopMenu::View) {
                            None
                        } else {
                            Some(TopMenu::View)
                        };
                        cx.notify();
                    }),
                )),
        )
}

fn menu_trigger_btn(
    id: impl Into<SharedString>,
    ic: Icon,
    label: impl Into<SharedString>,
    open: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let fg = if open { accent() } else { text_primary() };
    div()
        .id(id.into())
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(if open { accent_soft() } else { bg_elevated() })
        .border_1()
        .border_color(if open { accent() } else { border_subtle() })
        .text_xs()
        .text_color(fg)
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_1()
        .hover(|s| s.bg(bg_hover()))
        .on_click(on_click)
        .child(render_icon(ic, 13.0, if open { accent() } else { text_muted() }))
        .child(label.into())
}

pub fn render_top_menu_dropdown(
    app: &ConsuoApp,
    menu: TopMenu,
    cx: &mut Context<ConsuoApp>,
) -> impl IntoElement + use<> {
    let current_render = app.state.render_mode;
    let right_offset = match menu {
        TopMenu::File => px(142.0),
        TopMenu::View => px(12.0),
    };

    let mut panel = div()
        .absolute()
        .top(px(48.0))
        .right(right_offset)
        .w(px(210.0))
        .p_1()
        .rounded_md()
        .bg(bg_panel())
        .border_1()
        .border_color(border_subtle())
        .shadow_lg()
        .flex()
        .flex_col()
        .gap_1();

    match menu {
        TopMenu::File => {
            panel = panel
                .child(dropdown_item(
                    "menu-new",
                    Icon::Plus,
                    "New Pattern (40×40)",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = None;
                        this.state.new_project();
                        cx.notify();
                    }),
                ))
                .child(dropdown_item(
                    "menu-open",
                    Icon::FolderOpen,
                    "Open Project...",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = None;
                        this.open_project_async(cx);
                        cx.notify();
                    }),
                ))
                .child(dropdown_item(
                    "menu-save",
                    Icon::ArrowDownTray,
                    "Save Project (.consuo.svg)",
                    false,
                    cx.listener(|this, _, window, cx| {
                        this.state.open_menu = None;
                        this.save_project_async(false, window, cx);
                        cx.notify();
                    }),
                ));

            if !app.state.recent_projects.is_empty() {
                panel = panel
                    .child(div().h(px(1.0)).w_full().bg(border_subtle()).my_1())
                    .child(div().px_2().child(section_title("OPEN RECENT")));
                for (i, (path, _title)) in app.state.recent_projects.iter().take(5).enumerate() {
                    let path_clone = path.clone();
                    let label = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Untitled")
                        .to_string();
                    panel = panel.child(dropdown_item(
                        format!("menu-recent-{i}"),
                        Icon::FolderOpen,
                        label,
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.state.open_menu = None;
                            this.state.open_project_path(path_clone.clone());
                            cx.notify();
                        }),
                    ));
                }
            }

            panel = panel
                .child(div().h(px(1.0)).w_full().bg(border_subtle()).my_1())
                .child(dropdown_item(
                    "menu-imp-png",
                    Icon::Photo,
                    "Import PNG Pixel Art...",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = None;
                        this.import_png_async(cx);
                        cx.notify();
                    }),
                ))
                .child(dropdown_item(
                    "menu-imp-psd",
                    Icon::Square3Stack3d,
                    "Import Photoshop (.psd)...",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = None;
                        this.import_psd_async(cx);
                        cx.notify();
                    }),
                ))
                .child(dropdown_item(
                    "menu-imp-oxs",
                    Icon::ArrowUpTray,
                    "Import OXS Chart...",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = None;
                        this.import_oxs_async(cx);
                        cx.notify();
                    }),
                ))
                .child(dropdown_item(
                    "menu-imp-pk-pdf",
                    Icon::ArrowUpTray,
                    "Import Pattern Keeper PDF...",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = None;
                        this.import_pk_pdf_async(cx);
                        cx.notify();
                    }),
                ))
                .child(div().h(px(1.0)).w_full().bg(border_subtle()).my_1())
                .child(dropdown_item(
                    "menu-exp-pdf-color",
                    Icon::ArrowDownTray,
                    "Export PDF Chart (Color)...",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = None;
                        this.export_pdf_async(true, cx);
                        cx.notify();
                    }),
                ))
                .child(dropdown_item(
                    "menu-exp-pdf-bw",
                    Icon::ArrowDownTray,
                    "Export PDF Chart (B&W)...",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = None;
                        this.export_pdf_async(false, cx);
                        cx.notify();
                    }),
                ))
                .child(dropdown_item(
                    "menu-exp-oxs",
                    Icon::ArrowDownTray,
                    "Export OXS Chart...",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.open_menu = None;
                        this.export_oxs_async(cx);
                        cx.notify();
                    }),
                ));
        }
        TopMenu::View => {
            for mode in [
                CanvasRenderMode::PixelArt,
                CanvasRenderMode::RealisticStitch,
                CanvasRenderMode::SymbolsColor,
                CanvasRenderMode::SymbolsBw,
            ] {
                panel = panel.child(dropdown_item(
                    format!("menu-view-{mode:?}"),
                    Icon::Squares2x2,
                    mode.label(),
                    current_render == mode,
                    cx.listener(move |this, _, _, cx| {
                        this.state.render_mode = mode;
                        this.state.open_menu = None;
                        cx.notify();
                    }),
                ));
            }
            panel = panel
                .child(div().h(px(1.0)).w_full().bg(border_subtle()).my_1())
                .child(dropdown_item(
                    "menu-canvas-settings",
                    Icon::Swatch,
                    "Canvas & Fabric Settings",
                    app.state.canvas_settings_open,
                    cx.listener(|this, _, _, cx| {
                        this.state.canvas_settings_open = !this.state.canvas_settings_open;
                        this.state.open_menu = None;
                        cx.notify();
                    }),
                ))
                .child(dropdown_item(
                    "menu-toggle-minimap",
                    Icon::Photo,
                    "Show Minimap",
                    app.state.show_minimap,
                    cx.listener(|this, _, _, cx| {
                        this.state.show_minimap = !this.state.show_minimap;
                        this.state.open_menu = None;
                        cx.notify();
                    }),
                ))
                .child(dropdown_item(
                    "menu-reset-view",
                    Icon::ArrowsRightLeft,
                    "Reset Zoom & Position",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.state.reset_view();
                        this.state.open_menu = None;
                        cx.notify();
                    }),
                ));
        }
    }

    div()
        .id("top-menu-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.state.open_menu = None;
                cx.notify();
            }),
        )
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                this.state.open_menu = None;
                cx.notify();
            }),
        )
        .child(panel.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        }))
}

fn dropdown_item(
    id: impl Into<SharedString>,
    ic: Icon,
    label: impl Into<SharedString>,
    checked: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let fg = if checked { accent() } else { text_primary() };
    div()
        .id(id.into())
        .px_2()
        .py_1()
        .rounded_sm()
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .bg(if checked { accent_soft() } else { bg_panel() })
        .hover(|s| s.bg(bg_hover()))
        .on_click(on_click)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(render_icon(ic, 13.0, if checked { accent() } else { text_muted() }))
                .child(div().text_xs().text_color(fg).child(label.into())),
        )
        .when(checked, |el| el.child(render_icon(Icon::Check, 12.0, accent())))
}

fn mode_tab(
    ic: Icon,
    label: impl Into<SharedString>,
    target: AppMode,
    current: AppMode,
    cx: &mut Context<ConsuoApp>,
) -> impl IntoElement {
    let active = current == target;
    let label: SharedString = label.into();
    let fg = if active { accent() } else { text_primary() };
    div()
        .id(SharedString::from(format!("mode-tab-{target:?}")))
        .px_2()
        .py_1()
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_1()
        .bg(if active { accent_soft() } else { bg_panel() })
        .text_color(fg)
        .hover(|s| s.bg(bg_hover()))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.mode = target;
            if target == AppMode::Stitch {
                this.state.highlight_active_color = true;
            }
            cx.notify();
        }))
        .child(render_icon(ic, 14.0, fg))
        .child(label)
}

fn action_btn(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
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
        .child(label.into())
}

fn icon_label_btn(
    id: impl Into<SharedString>,
    ic: Icon,
    label: impl Into<SharedString>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(bg_elevated())
        .border_1()
        .border_color(border_subtle())
        .text_xs()
        .text_color(text_primary())
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_1()
        .hover(|s| s.bg(bg_hover()))
        .on_click(on_click)
        .child(render_icon(ic, 13.0, text_muted()))
        .child(label.into())
}

fn icon_btn(
    id: impl Into<SharedString>,
    ic: Icon,
    color: gpui::Rgba,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
        .p_1()
        .rounded_sm()
        .bg(bg_elevated())
        .border_1()
        .border_color(border_subtle())
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(bg_hover()))
        .on_click(on_click)
        .child(render_icon(ic, 13.0, color))
}

fn tool_icon(tool: DesignTool) -> Icon {
    match tool {
        DesignTool::Pencil => Icon::Pencil,
        DesignTool::Eraser => Icon::Backspace,
        DesignTool::Fill => Icon::Sparkles,
        DesignTool::Eyedropper => Icon::EyeDropper,
        DesignTool::Backstitch => Icon::Minus,
    }
}

pub fn render_left_tool_rail(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let st = &app.state;
    let is_stitch = st.mode == AppMode::Stitch;

    let mut rail = div()
        .w(px(154.0))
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
        let remaining = total.saturating_sub(done);
        let pct = if total > 0 {
            (done as f32 / total as f32) * 100.0
        } else {
            0.0
        };
        let elapsed = st.current_session_secs();
        let mins = elapsed / 60;
        let secs = elapsed % 60;
        let rate_per_hr = if elapsed >= 10 && st.session_stitches_marked > 0 {
            Some((st.session_stitches_marked as f32) / (elapsed as f32 / 3600.0))
        } else {
            None
        };
        let eta_text = match rate_per_hr {
            Some(r) if r > 1.0 && remaining > 0 => {
                let hrs = remaining as f32 / r;
                format!("~{hrs:.1}h left ({r:.0}/hr)")
            }
            _ => format!("{} session st", st.session_stitches_marked),
        };
        let bs_done = st.project.progress.completed_backstitches.len();
        let bs_total = st.project.visible_backstitches().len();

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
                    )
                    .when(bs_total > 0, |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(text_muted())
                                .child(format!("{bs_done} / {bs_total} backstitch")),
                        )
                    }),
            )
            .child(toggle_pill_icon(
                "stitch-mark-tool",
                Icon::CheckCircle,
                "Mark Stitches",
                st.stitch_tool == StitchTool::MarkStitch,
                cx.listener(|this, _, _, cx| {
                    this.state.stitch_tool = StitchTool::MarkStitch;
                    cx.notify();
                }),
            ))
            .child(toggle_pill_icon(
                "stitch-park-tool",
                Icon::Swatch,
                "Park Thread (P)",
                st.stitch_tool == StitchTool::ParkThread,
                cx.listener(|this, _, _, cx| {
                    this.state.stitch_tool = StitchTool::ParkThread;
                    cx.notify();
                }),
            ))
            .child(toggle_pill_icon(
                "stitch-isolate",
                Icon::Funnel,
                "Isolate Color (H)",
                st.highlight_active_color,
                cx.listener(|this, _, _, cx| {
                    this.state.highlight_active_color = !this.state.highlight_active_color;
                    cx.notify();
                }),
            ))
            .child(section_title("SESSION"))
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
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(text_primary())
                            .child(format!("{mins:02}:{secs:02}")),
                    )
                    .child(div().text_xs().text_color(text_muted()).child(eta_text))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .child(action_btn(
                                "session-toggle",
                                if st.session_running_since.is_some() {
                                    "Pause"
                                } else {
                                    "Start"
                                },
                                cx.listener(|this, _, _, cx| {
                                    this.state.toggle_session_timer();
                                    cx.notify();
                                }),
                            ))
                            .child(action_btn(
                                "session-reset",
                                "Reset",
                                cx.listener(|this, _, _, cx| {
                                    this.state.reset_session_timer();
                                    cx.notify();
                                }),
                            )),
                    ),
            );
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
            let fg = if active { accent() } else { text_primary() };
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("tool-{tool:?}")))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .text_xs()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_2()
                    .bg(if active { accent_soft() } else { bg_elevated() })
                    .border_1()
                    .border_color(if active { accent() } else { border_subtle() })
                    .text_color(fg)
                    .hover(|s| s.bg(bg_hover()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.tool = tool;
                        cx.notify();
                    }))
                    .child(render_icon(tool_icon(tool), 14.0, fg))
                    .child(tool.label()),
            );
        }

        rail = rail
            .child(section_title("OPTIONS"))
            .child(toggle_pill_icon(
                "sym-toggle",
                Icon::ArrowsRightLeft,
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
            .child(toggle_pill_icon(
                "design-isolate",
                Icon::Funnel,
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
                    .child(icon_label_btn(
                        "btn-undo",
                        Icon::ArrowUturnLeft,
                        "Undo",
                        cx.listener(|this, _, _, cx| {
                            if this.state.history.undo(&mut this.state.project) {
                                this.state.invalidate_render_cache();
                            }
                            cx.notify();
                        }),
                    ))
                    .child(icon_label_btn(
                        "btn-redo",
                        Icon::ArrowUturnRight,
                        "Redo",
                        cx.listener(|this, _, _, cx| {
                            if this.state.history.redo(&mut this.state.project) {
                                this.state.invalidate_render_cache();
                            }
                            cx.notify();
                        }),
                    )),
            );
    }

    rail
}

pub fn render_right_dock(app: &ConsuoApp, cx: &mut Context<ConsuoApp>) -> impl IntoElement {
    let st = &app.state;
    let est = &st.cached_estimate;
    let hex_focused = st.active_text_field == Some(TextFieldTarget::HexLookup);

    // Live DMC / Hex lookup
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

    let mut palette_list = div()
        .id("palette-scroll")
        .flex_1()
        .min_h(px(90.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1();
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
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .bg(if selected { accent_soft() } else { bg_elevated() })
                .border_2()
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
                                .border_2()
                                .border_color(if selected { rgb(0xffffff) } else { rgb(0x000000) }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .when(selected, |el| el.font_weight(gpui::FontWeight::BOLD))
                                .text_color(if selected { rgb(0xffffff) } else { text_primary() })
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
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("pal-del-{idx}")))
                                .p_1()
                                .rounded_sm()
                                .hover(|s| s.bg(bg_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.remove_palette_entry(idx as u16);
                                    cx.notify();
                                }))
                                .child(render_icon(Icon::XMark, 12.0, text_muted())),
                        ),
                ),
        );
    }

    // Layers section: collapsible Photoshop-style layer groups + Ctrl/Shift+click multi-select + right-click menu
    let active_layer_idx = st.project.active_layer;
    let active_layer_opacity = st
        .project
        .layers
        .get(active_layer_idx)
        .map_or(1.0, |l| l.opacity);
    let layer_count = st.project.layers.len();
    let mut layers_box = div()
        .id("layers-scroll")
        .flex_1()
        .min_h(px(64.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1();

    // Walk layers top-to-bottom, grouping consecutive layers sharing the same `group` folder
    let mut emitted_groups: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (idx, layer) in st.project.layers.iter().enumerate().rev() {
        if let Some(group_name) = &layer.group {
            let is_collapsed = st.collapsed_groups.contains(group_name);
            if emitted_groups.insert(group_name.clone()) {
                let group_count = st
                    .project
                    .layers
                    .iter()
                    .filter(|l| l.group.as_deref() == Some(group_name.as_str()))
                    .count();
                let group_any_vis = st
                    .project
                    .layers
                    .iter()
                    .any(|l| l.group.as_deref() == Some(group_name.as_str()) && l.visible);
                let g_toggle = group_name.clone();
                let g_vis = group_name.clone();
                layers_box = layers_box.child(
                    div()
                        .id(SharedString::from(format!("layer-grp-{idx}")))
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .flex_shrink_0()
                        .bg(bg_app())
                        .border_1()
                        .border_color(border_subtle())
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.state.collapsed_groups.remove(&g_toggle) {
                                this.state.collapsed_groups.insert(g_toggle.clone());
                            }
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
                                        .text_color(text_muted())
                                        .child(if is_collapsed { "▸" } else { "▾" }),
                                )
                                .child(render_icon(Icon::FolderOpen, 13.0, accent()))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(text_primary())
                                        .child(format!("{group_name} ({group_count})")),
                                ),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("layer-grp-vis-{idx}")))
                                .p_1()
                                .rounded_sm()
                                .hover(|s| s.bg(bg_hover()))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.toggle_group_visibility(&g_vis);
                                    cx.notify();
                                }))
                                .child(render_icon(
                                    if group_any_vis {
                                        Icon::Eye
                                    } else {
                                        Icon::EyeSlash
                                    },
                                    13.0,
                                    if group_any_vis {
                                        status_owned()
                                    } else {
                                        text_muted()
                                    },
                                )),
                        ),
                );
            }
            if is_collapsed {
                continue;
            }
        }

        let is_active = active_layer_idx == idx;
        let is_selected = st.selected_layers.contains(&idx);
        let op_pct = (layer.opacity * 100.0).round() as u32;
        let indented = layer.group.is_some();
        layers_box = layers_box.child(
            div()
                .id(SharedString::from(format!("layer-row-{idx}")))
                .when(indented, |el| el.ml_3())
                .px_2()
                .py_1()
                .rounded_sm()
                .flex_shrink_0()
                .bg(if is_selected { accent_soft() } else { bg_elevated() })
                .border_2()
                .border_color(if is_active {
                    accent()
                } else if is_selected {
                    rgb(0x8a5444)
                } else {
                    border_subtle()
                })
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        let multi = event.modifiers.control
                            || event.modifiers.shift
                            || event.modifiers.platform;
                        this.state.select_layer(idx, multi);
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        if !this.state.selected_layers.contains(&idx) {
                            this.state.select_layer(idx, false);
                        }
                        this.state.open_menu = None;
                        this.state.layer_context_menu = Some((idx, event.position));
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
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
                                .p_1()
                                .rounded_sm()
                                .hover(|s| s.bg(bg_hover()))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(l) = this.state.project.layers.get_mut(idx) {
                                        l.locked = !l.locked;
                                    }
                                    cx.notify();
                                }))
                                .child(render_icon(
                                    if layer.locked {
                                        Icon::LockClosed
                                    } else {
                                        Icon::LockOpen
                                    },
                                    13.0,
                                    if layer.locked {
                                        status_low()
                                    } else {
                                        text_muted()
                                    },
                                )),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("layer-vis-{idx}")))
                                .p_1()
                                .rounded_sm()
                                .hover(|s| s.bg(bg_hover()))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(l) = this.state.project.layers.get_mut(idx) {
                                        l.visible = !l.visible;
                                    }
                                    this.state.dirty = true;
                                    this.state.invalidate_render_cache();
                                    cx.notify();
                                }))
                                .child(render_icon(
                                    if layer.visible {
                                        Icon::Eye
                                    } else {
                                        Icon::EyeSlash
                                    },
                                    13.0,
                                    if layer.visible {
                                        status_owned()
                                    } else {
                                        text_muted()
                                    },
                                )),
                        ),
                ),
        );
    }

    let layer_opacity_slider = render_opacity_slider(
        "layer-op-slider",
        "Opacity",
        active_layer_opacity,
        SliderKind::LayerOpacity,
        cx,
    );

    // Reference Image Underlay / Overlay section (with Move, Center, Opacity & Scale sliders)
    let ref_section = if let Some(ref_img) = &st.project.reference_image {
        let ref_op = ref_img.opacity;
        let ref_scale_norm = ((ref_img.scale - 0.2) / 2.8).clamp(0.0, 1.0);
        let sc_pct = (ref_img.scale * 100.0).round() as u32;
        let ref_slider = render_opacity_slider("ref-op-slider", "Opacity", ref_op, SliderKind::RefOpacity, cx);
        let scale_slider = render_opacity_slider("ref-sc-slider", &format!("Scale {sc_pct}%"), ref_scale_norm, SliderKind::RefScale, cx);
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
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(render_icon(Icon::Photo, 13.0, accent()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(text_primary())
                                    .child(ref_img.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(icon_btn(
                                "ref-vis",
                                if ref_img.visible {
                                    Icon::Eye
                                } else {
                                    Icon::EyeSlash
                                },
                                if ref_img.visible {
                                    status_owned()
                                } else {
                                    text_muted()
                                },
                                cx.listener(|this, _, _, cx| {
                                    if let Some(r) = &mut this.state.project.reference_image {
                                        r.visible = !r.visible;
                                        this.state.dirty = true;
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(action_btn(
                                "ref-order",
                                if ref_img.above_stitches { "Over" } else { "Under" },
                                cx.listener(|this, _, _, cx| {
                                    if let Some(r) = &mut this.state.project.reference_image {
                                        r.above_stitches = !r.above_stitches;
                                        this.state.dirty = true;
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(icon_btn(
                                "ref-clear",
                                Icon::XMark,
                                status_missing(),
                                cx.listener(|this, _, _, cx| {
                                    this.state.project.reference_image = None;
                                    this.state.ref_render_image = None;
                                    this.state.moving_ref_image = false;
                                    this.state.dirty = true;
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(toggle_pill_icon(
                        "ref-move-toggle",
                        Icon::ArrowsRightLeft,
                        if st.moving_ref_image { "Done Moving" } else { "Move on Canvas" },
                        st.moving_ref_image,
                        cx.listener(|this, _, _, cx| {
                            this.state.moving_ref_image = !this.state.moving_ref_image;
                            cx.notify();
                        }),
                    ))
                    .child(action_btn(
                        "ref-center",
                        "Center",
                        cx.listener(|this, _, _, cx| {
                            if let Some(r) = &mut this.state.project.reference_image {
                                r.offset_x = 0.0;
                                r.offset_y = 0.0;
                                r.scale = 1.0;
                                this.state.dirty = true;
                            }
                            cx.notify();
                        }),
                    )),
            )
            .child(ref_slider)
            .child(scale_slider)
    } else {
        div()
            .text_xs()
            .text_color(text_muted())
            .child("No reference image. Click + Ref above to trace over a photo/sketch.")
    };

    let mut lookup_results = div().flex().flex_col().gap_1();
    for (i, (tid, name, col_rgb, de)) in lookup_matches.into_iter().enumerate() {
        let tid_add = tid.clone();
        let tid_swap = tid.clone();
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
                                .bg(rgb_bytes_to_hsla(col_rgb)),
                        )
                        .child(div().text_xs().text_color(text_primary()).child(label)),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("lookup-swap-{i}")))
                        .p_1()
                        .rounded_sm()
                        .hover(|s| s.bg(accent_soft()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.replace_active_palette_color(tid_swap.clone());
                            cx.notify();
                        }))
                        .child(render_icon(Icon::ArrowsRightLeft, 12.0, accent())),
                ),
        );
    }

    let splitter = div()
        .id("right-dock-splitter")
        .w_full()
        .h(px(10.0))
        .flex_shrink_0()
        .cursor(gpui::CursorStyle::ResizeUpDown)
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                this.state.dragging_dock_splitter = true;
                this.state.last_splitter_y = Some(f32::from(event.position.y));
                cx.notify();
            }),
        )
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
            if this.state.dragging_dock_splitter {
                let y = f32::from(event.position.y);
                if let Some(prev_y) = this.state.last_splitter_y {
                    let dy = prev_y - y; // dragging up increases bottom layers height
                    this.state.layers_panel_height =
                        (this.state.layers_panel_height + dy).clamp(96.0, 420.0);
                    this.state.last_splitter_y = Some(y);
                    cx.notify();
                }
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _event: &MouseUpEvent, _, cx| {
                this.state.dragging_dock_splitter = false;
                this.state.last_splitter_y = None;
                cx.notify();
            }),
        )
        .child(
            div()
                .w(px(36.0))
                .h(px(3.0))
                .rounded_full()
                .bg(border_subtle()),
        );

    let top_region = div()
        .flex_1()
        .min_h(px(160.0))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .child(section_title("DMC / RGB PICKER"))
                .child(action_btn(
                    "toggle-rgb-picker",
                    if st.picker_open { "Hide Picker" } else { "Show Picker" },
                    cx.listener(|this, _, _, cx| {
                        this.state.picker_open = !this.state.picker_open;
                        cx.notify();
                    }),
                )),
        )
        .when(st.picker_open, |el| {
            el.child(div().flex_shrink_0().child(render_color_picker(app, cx)))
        })
        .child(
            div()
                .id("hex-lookup-input")
                .flex_shrink_0()
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(bg_app())
                .border_1()
                .border_color(if hex_focused { accent() } else { border_subtle() })
                .flex()
                .items_center()
                .gap_2()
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
                .child(render_icon(Icon::MagnifyingGlass, 13.0, text_muted()))
                .child(if st.hex_lookup_query.is_empty() {
                    "Type #RRGGBB, DMC code, or name...".to_string()
                } else {
                    format!("{}{}", st.hex_lookup_query, if hex_focused { "|" } else { "" })
                }),
        )
        .child(div().flex_shrink_0().child(lookup_results))
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .child(section_title(format!(
                    "PROJECT PALETTE ({})",
                    st.project.palette.len()
                )))
                .child(icon_label_btn(
                    "pal-clean-unused",
                    Icon::Trash,
                    "Clean",
                    cx.listener(|this, _, _, cx| {
                        this.state.clean_unused_palette();
                        cx.notify();
                    }),
                )),
        )
        .child(palette_list);

    let bottom_region = div()
        .h(px(st.layers_panel_height))
        .flex_shrink_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(render_icon(Icon::Square3Stack3d, 13.0, text_muted()))
                        .child(section_title(format!("LAYERS ({layer_count})"))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(icon_label_btn("btn-add-layer", Icon::Plus, "Layer", cx.listener(|this, _, _, cx| {
                            let n = this.state.project.layers.len() + 1;
                            let new_idx = this.state.project.add_layer(format!("Layer {n}"));
                            this.state.select_layer(new_idx, false);
                            this.state.dirty = true;
                            cx.notify();
                        })))
                        .child(icon_label_btn("btn-add-ref", Icon::Photo, "Ref", cx.listener(|this, _, _, cx| {
                            this.load_reference_image_async(cx);
                            cx.notify();
                        }))),
                ),
        )
        .child(div().flex_shrink_0().child(layer_opacity_slider))
        .child(layers_box);

    let has_ref = st.project.reference_image.is_some();
    let ref_open = st.ref_panel_open;

    div()
        .w(px(304.0))
        .h_full()
        .overflow_hidden()
        .bg(bg_panel())
        .border_l_1()
        .border_color(border_subtle())
        .p_3()
        .flex()
        .flex_col()
        .child(top_region)
        .child(splitter)
        .child(bottom_region)
        .when(has_ref, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .pt_2()
                    .mt_2()
                    .border_t_1()
                    .border_color(border_subtle())
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .id("toggle-ref-panel")
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.ref_panel_open = !this.state.ref_panel_open;
                                cx.notify();
                            }))
                            .child(section_title(if ref_open {
                                "REFERENCE UNDERLAY ▾"
                            } else {
                                "REFERENCE UNDERLAY ▸"
                            }))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(text_muted())
                                    .child(if ref_open { "Hide" } else { "Show" }),
                            ),
                    )
                    .when(ref_open, |panel| panel.child(ref_section)),
            )
        })
}

#[derive(Clone, Copy)]
enum SliderKind {
    LayerOpacity,
    RefOpacity,
    RefScale,
}

fn render_opacity_slider(
    id: &'static str,
    label: &str,
    value: f32,
    kind: SliderKind,
    cx: &mut Context<ConsuoApp>,
) -> impl IntoElement + use<> {
    let text_label = match kind {
        SliderKind::RefScale => label.to_string(),
        _ => {
            let pct = (value.clamp(0.0, 1.0) * 100.0).round() as u32;
            format!("{label} {pct}%")
        }
    };
    let entity = cx.entity().clone();

    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(76.0))
                .text_xs()
                .text_color(text_muted())
                .child(text_label),
        )
        .child(
            div()
                .id(id)
                .flex_1()
                .h(px(16.0))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        match kind {
                            SliderKind::LayerOpacity => {
                                this.state.dragging_layer_opacity = true;
                                this.update_layer_opacity_from_position(event.position);
                            }
                            SliderKind::RefOpacity => {
                                this.state.dragging_ref_opacity = true;
                                this.update_ref_opacity_from_position(event.position);
                            }
                            SliderKind::RefScale => {
                                this.state.dragging_ref_scale = true;
                                this.update_ref_scale_from_position(event.position);
                            }
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    match kind {
                        SliderKind::LayerOpacity if this.state.dragging_layer_opacity => {
                            this.update_layer_opacity_from_position(event.position);
                            cx.notify();
                        }
                        SliderKind::RefOpacity if this.state.dragging_ref_opacity => {
                            this.update_ref_opacity_from_position(event.position);
                            cx.notify();
                        }
                        SliderKind::RefScale if this.state.dragging_ref_scale => {
                            this.update_ref_scale_from_position(event.position);
                            cx.notify();
                        }
                        _ => {}
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, _event: &MouseUpEvent, _, cx| {
                        match kind {
                            SliderKind::LayerOpacity => this.state.dragging_layer_opacity = false,
                            SliderKind::RefOpacity => this.state.dragging_ref_opacity = false,
                            SliderKind::RefScale => this.state.dragging_ref_scale = false,
                        }
                        cx.notify();
                    }),
                )
                .child(
                    canvas(
                        move |bounds, _window, cx| {
                            entity.update(cx, |this, _| match kind {
                                SliderKind::LayerOpacity => this.last_layer_op_bounds = Some(bounds),
                                SliderKind::RefOpacity => this.last_ref_op_bounds = Some(bounds),
                                SliderKind::RefScale => this.last_ref_scale_bounds = Some(bounds),
                            });
                            bounds
                        },
                        move |bounds: Bounds<Pixels>, _, window: &mut Window, _cx| {
                            let ox = f32::from(bounds.origin.x);
                            let oy = f32::from(bounds.origin.y);
                            let w = f32::from(bounds.size.width).max(1.0);
                            let h = f32::from(bounds.size.height);
                            let cy = oy + h * 0.5;
                            let frac = value.clamp(0.0, 1.0);

                            // Track background
                            window.paint_quad(fill(
                                Bounds::new(point(px(ox), px(cy - 2.0)), size(px(w), px(4.0))),
                                border_subtle(),
                            ));
                            // Filled portion
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(px(ox), px(cy - 2.0)),
                                    size(px(w * frac), px(4.0)),
                                ),
                                accent(),
                            ));
                            // Thumb
                            let tx = ox + w * frac;
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(px(tx - 5.0), px(cy - 5.0)),
                                    size(px(10.0), px(10.0)),
                                ),
                                rgb(0xffffff),
                            ));
                        },
                    )
                    .size_full(),
                ),
        )
}

pub fn render_layer_context_menu(
    app: &ConsuoApp,
    target_idx: usize,
    pos: Point<Pixels>,
    cx: &mut Context<ConsuoApp>,
) -> impl IntoElement + use<> {
    let layer_count = app.state.project.layers.len();
    let selected_count = app.state.selected_layers.len();
    let can_up = target_idx + 1 < layer_count;
    let can_down = target_idx > 0;
    let can_merge = selected_count >= 2;
    let can_delete = layer_count > 1;

    // Position slightly to the left of the right-edge cursor so it always stays inside the window
    let menu_x = (f32::from(pos.x) - 180.0).max(8.0);
    let menu_y = (f32::from(pos.y) - 10.0).max(48.0);

    let mut panel = div()
        .absolute()
        .left(px(menu_x))
        .top(px(menu_y))
        .w(px(196.0))
        .p_1()
        .rounded_md()
        .bg(bg_panel())
        .border_1()
        .border_color(border_subtle())
        .shadow_lg()
        .flex()
        .flex_col()
        .gap_1();

    if can_up {
        panel = panel.child(dropdown_item(
            "ctx-layer-up",
            Icon::ArrowUp,
            "Move Layer Up",
            false,
            cx.listener(move |this, _, _, cx| {
                this.state.project.move_layer_up(target_idx);
                this.state.sync_selected_layers_to_active();
                this.state.dirty = true;
                this.state.invalidate_render_cache();
                this.state.layer_context_menu = None;
                cx.notify();
            }),
        ));
    }
    if can_down {
        panel = panel.child(dropdown_item(
            "ctx-layer-down",
            Icon::ArrowDown,
            "Move Layer Down",
            false,
            cx.listener(move |this, _, _, cx| {
                this.state.project.move_layer_down(target_idx);
                this.state.sync_selected_layers_to_active();
                this.state.dirty = true;
                this.state.invalidate_render_cache();
                this.state.layer_context_menu = None;
                cx.notify();
            }),
        ));
    }
    panel = panel.child(dropdown_item(
        "ctx-layer-dup",
        Icon::DocumentDuplicate,
        "Duplicate Layer",
        false,
        cx.listener(move |this, _, _, cx| {
            this.state.project.duplicate_layer(target_idx);
            this.state.sync_selected_layers_to_active();
            this.state.dirty = true;
            this.state.invalidate_render_cache();
            this.state.layer_context_menu = None;
            cx.notify();
        }),
    ));
    if can_merge {
        panel = panel.child(dropdown_item(
            "ctx-layer-merge",
            Icon::Square3Stack3d,
            format!("Merge Selected ({selected_count})"),
            true,
            cx.listener(|this, _, _, cx| {
                this.state.merge_selected_layers();
                this.state.layer_context_menu = None;
                cx.notify();
            }),
        ));
    }
    if can_delete {
        panel = panel
            .child(div().h(px(1.0)).w_full().bg(border_subtle()).my_1())
            .child(dropdown_item(
                "ctx-layer-del",
                Icon::Trash,
                "Delete Layer",
                false,
                cx.listener(move |this, _, _, cx| {
                    this.state.project.delete_layer(target_idx);
                    this.state.sync_selected_layers_to_active();
                    this.state.dirty = true;
                    this.state.invalidate_render_cache();
                    this.state.layer_context_menu = None;
                    cx.notify();
                }),
            ));
    }

    div()
        .id("layer-ctx-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.state.layer_context_menu = None;
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                this.state.layer_context_menu = None;
                cx.notify();
            }),
        )
        .child(panel.on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        }))
}

pub fn render_close_prompt_modal(
    app: &ConsuoApp,
    cx: &mut Context<ConsuoApp>,
) -> impl IntoElement + use<> {
    let title = app.state.project.title.clone();
    div()
        .id("close-prompt-backdrop")
        .absolute()
        .inset_0()
        .bg(gpui::rgba(0x00000099))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(380.0))
                .p_4()
                .rounded_md()
                .bg(bg_panel())
                .border_1()
                .border_color(border_subtle())
                .shadow_lg()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(text_primary())
                        .child("Unsaved Changes"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(text_muted())
                        .child(format!(
                            "Do you want to save changes to \"{title}\" before closing?"
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(action_btn(
                            "close-cancel",
                            "Cancel",
                            cx.listener(|this, _, _, cx| {
                                this.state.show_close_prompt = false;
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .id("close-discard")
                                .px_3()
                                .py_1()
                                .rounded_sm()
                                .bg(bg_elevated())
                                .border_1()
                                .border_color(status_missing())
                                .text_xs()
                                .text_color(status_missing())
                                .cursor_pointer()
                                .hover(|s| s.bg(bg_hover()))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.state.dirty = false;
                                    this.state.show_close_prompt = false;
                                    consuo_io::StashStore::clear_autosave();
                                    window.remove_window();
                                    cx.notify();
                                }))
                                .child("Don't Save"),
                        )
                        .child(
                            div()
                                .id("close-save")
                                .px_3()
                                .py_1()
                                .rounded_sm()
                                .bg(accent())
                                .text_xs()
                                .text_color(rgb(0xffffff))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.save_project_async(true, window, cx);
                                }))
                                .child("Save"),
                        ),
                ),
        )
}

pub fn render_recovery_modal(cx: &mut Context<ConsuoApp>) -> impl IntoElement + use<> {
    div()
        .id("recovery-backdrop")
        .absolute()
        .inset_0()
        .bg(gpui::rgba(0x00000099))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(380.0))
                .p_4()
                .rounded_md()
                .bg(bg_panel())
                .border_1()
                .border_color(border_subtle())
                .shadow_lg()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(text_primary())
                        .child("Recover Unsaved Work?"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(text_muted())
                        .child("An autosave from a previous session was found. Would you like to restore it?"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(action_btn(
                            "recover-discard",
                            "Discard",
                            cx.listener(|this, _, _, cx| {
                                this.state.discard_autosave();
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .id("recover-restore")
                                .px_3()
                                .py_1()
                                .rounded_sm()
                                .bg(accent())
                                .text_xs()
                                .text_color(rgb(0xffffff))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.recover_autosave();
                                    cx.notify();
                                }))
                                .child("Recover"),
                        ),
                ),
        )
}

pub fn render_import_modal(
    app: &ConsuoApp,
    cx: &mut Context<ConsuoApp>,
) -> impl IntoElement + use<> {
    let Some(cfg) = &app.state.pending_import else {
        return div().id("import-modal-empty");
    };
    let filename = cfg
        .path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Image")
        .to_string();
    let is_psd = cfg.is_psd;
    let orig_w = cfg.orig_width;
    let orig_h = cfg.orig_height;
    let resize_enabled = cfg.resize_enabled;
    let tw = cfg.target_width;
    let th = cfg.target_height;
    let max_colors = cfg.max_colors;
    let dither = cfg.dither;
    let cotton_only = cfg.cotton_only;
    let owned_only = cfg.owned_only;
    let has_stash = app.state.stash.owned_count() > 0;

    let mut body = div()
        .w(px(440.0))
        .p_4()
        .rounded_md()
        .bg(bg_panel())
        .border_1()
        .border_color(border_subtle())
        .shadow_lg()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(text_primary())
                .child(if is_psd {
                    format!("Import Photoshop PSD — {filename}")
                } else {
                    format!("Import Image — {filename} ({orig_w}×{orig_h} px)")
                }),
        );

    if !is_psd {
        let mut color_pills = div().flex().items_center().gap_1().child(toggle_pill(
            "imp-col-exact",
            "Exact",
            max_colors.is_none(),
            cx.listener(|this, _, _, cx| {
                if let Some(c) = &mut this.state.pending_import {
                    c.max_colors = None;
                }
                cx.notify();
            }),
        ));
        for k in [8usize, 16, 24, 32, 48] {
            color_pills = color_pills.child(toggle_pill(
                format!("imp-col-{k}"),
                format!("{k}"),
                max_colors == Some(k),
                cx.listener(move |this, _, _, cx| {
                    if let Some(c) = &mut this.state.pending_import {
                        c.max_colors = Some(k);
                    }
                    cx.notify();
                }),
            ));
        }

        body = body
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_title("SIZE MODE"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(toggle_pill(
                                "imp-1to1",
                                "1:1 Pixel Art",
                                !resize_enabled,
                                cx.listener(|this, _, _, cx| {
                                    if let Some(c) = &mut this.state.pending_import {
                                        c.resize_enabled = false;
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(toggle_pill(
                                "imp-resize",
                                "Resize",
                                resize_enabled,
                                cx.listener(|this, _, _, cx| {
                                    if let Some(c) = &mut this.state.pending_import {
                                        c.resize_enabled = true;
                                    }
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .when(resize_enabled, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(div().text_xs().text_color(text_muted()).child("W:"))
                                .child(action_btn("imp-w-dec", "-10", cx.listener(|this, _, _, cx| {
                                    if let Some(c) = &mut this.state.pending_import {
                                        c.target_width = c.target_width.saturating_sub(10).max(8);
                                    }
                                    cx.notify();
                                })))
                                .child(div().px_1().text_xs().text_color(text_primary()).child(format!("{tw}")))
                                .child(action_btn("imp-w-inc", "+10", cx.listener(|this, _, _, cx| {
                                    if let Some(c) = &mut this.state.pending_import {
                                        c.target_width = (c.target_width + 10).min(400);
                                    }
                                    cx.notify();
                                }))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(div().text_xs().text_color(text_muted()).child("H:"))
                                .child(action_btn("imp-h-dec", "-10", cx.listener(|this, _, _, cx| {
                                    if let Some(c) = &mut this.state.pending_import {
                                        c.target_height = c.target_height.saturating_sub(10).max(8);
                                    }
                                    cx.notify();
                                })))
                                .child(div().px_1().text_xs().text_color(text_primary()).child(format!("{th}")))
                                .child(action_btn("imp-h-inc", "+10", cx.listener(|this, _, _, cx| {
                                    if let Some(c) = &mut this.state.pending_import {
                                        c.target_height = (c.target_height + 10).min(400);
                                    }
                                    cx.notify();
                                }))),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_title("MAX COLORS"))
                    .child(color_pills),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_title("DITHERING"))
                    .child(toggle_pill(
                        "imp-dither",
                        if dither { "Floyd-Steinberg: On" } else { "Floyd-Steinberg: Off" },
                        dither,
                        cx.listener(|this, _, _, cx| {
                            if let Some(c) = &mut this.state.pending_import {
                                c.dither = !c.dither;
                            }
                            cx.notify();
                        }),
                    )),
            );
    }

    body = body
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_title("DMC MATCHING"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(toggle_pill(
                            "imp-cotton-only",
                            "Cotton Only",
                            cotton_only,
                            cx.listener(|this, _, _, cx| {
                                if let Some(c) = &mut this.state.pending_import {
                                    c.cotton_only = !c.cotton_only;
                                }
                                cx.notify();
                            }),
                        ))
                        .when(has_stash, |el| {
                            el.child(toggle_pill(
                                "imp-owned-only",
                                "Owned Stash Only",
                                owned_only,
                                cx.listener(|this, _, _, cx| {
                                    if let Some(c) = &mut this.state.pending_import {
                                        c.owned_only = !c.owned_only;
                                    }
                                    cx.notify();
                                }),
                            ))
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .pt_2()
                .child(action_btn(
                    "imp-cancel",
                    "Cancel",
                    cx.listener(|this, _, _, cx| {
                        this.state.pending_import = None;
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .id("imp-confirm")
                        .px_3()
                        .py_1()
                        .rounded_sm()
                        .bg(accent())
                        .text_xs()
                        .text_color(rgb(0xffffff))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.execute_pending_import();
                            cx.notify();
                        }))
                        .child("Import"),
                ),
        );

    div()
        .id("import-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(gpui::rgba(0x00000099))
        .flex()
        .items_center()
        .justify_center()
        .child(body)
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
    let mut rows = div()
        .id("stash-scroll")
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .overflow_y_scroll();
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
                        .child(icon_btn(
                            format!("stash-dec-{i}"),
                            Icon::Minus,
                            text_primary(),
                            cx.listener(move |this, _, _, cx| {
                                this.state.adjust_stash(&tid_minus, -1);
                                cx.notify();
                            }),
                        ))
                        .child(icon_btn(
                            format!("stash-inc-{i}"),
                            Icon::Plus,
                            text_primary(),
                            cx.listener(move |this, _, _, cx| {
                                this.state.adjust_stash(&tid_plus, 1);
                                cx.notify();
                            }),
                        ))
                        .child(icon_label_btn(
                            format!("stash-add-{i}"),
                            Icon::Plus,
                            "Palette",
                            cx.listener(move |this, _, _, cx| {
                                let idx = this.state.project.ensure_palette_thread(tid_use.clone());
                                this.state.active_palette_idx = Some(idx);
                                this.state.status_message = format!("Added {tid_use} to project");
                                cx.notify();
                            }),
                        )),
                ),
        );
    }

    let mut line_pills = div().flex().items_center().gap_1().child(toggle_pill(
        "line-all",
        "All Lines",
        st.stash_line_filter.is_none(),
        cx.listener(|this, _, _, cx| {
            this.state.stash_line_filter = None;
            cx.notify();
        }),
    ));
    for line in DmcLine::ALL {
        line_pills = line_pills.child(toggle_pill(
            format!("line-{line:?}"),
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
                                .flex()
                                .items_center()
                                .gap_2()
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
                                .child(render_icon(Icon::MagnifyingGlass, 13.0, text_muted()))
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
                        .child(toggle_pill_icon(
                            "stash-owned-only",
                            Icon::Funnel,
                            "Owned Only",
                            st.stash_owned_only,
                            cx.listener(|this, _, _, cx| {
                                this.state.stash_owned_only = !this.state.stash_owned_only;
                                cx.notify();
                            }),
                        ))
                        .child(action_btn(
                            "stash-sort",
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
                ),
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
                                el.child(icon_label_btn(
                                    format!("shop-buy-{i}"),
                                    Icon::Check,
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
                .flex()
                .items_center()
                .gap_2()
                .child(render_icon(Icon::ShoppingBag, 18.0, accent()))
                .child(
                    div()
                        .text_base()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(text_primary())
                        .child(format!("Shopping List — {}", st.project.title)),
                ),
        )
        .child(rows)
}

pub fn render_canvas_settings_bar(
    app: &ConsuoApp,
    cx: &mut Context<ConsuoApp>,
) -> impl IntoElement + use<> {
    let st = &app.state;
    let w = st.project.width;
    let h = st.project.height;
    let count = st.project.fabric.count;
    let over = st.project.fabric.over_threads;
    let aida_rgb = st.project.fabric.color_rgb;

    div()
        .w_full()
        .px_3()
        .py_2()
        .bg(bg_elevated())
        .border_b_1()
        .border_color(border_subtle())
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().text_xs().text_color(text_muted()).child("W:"))
                        .child(action_btn("w-m10", "-10", cx.listener(move |this, _, _, cx| {
                            this.state.resize_canvas(w.saturating_sub(10), h);
                            cx.notify();
                        })))
                        .child(action_btn("w-m1", "-1", cx.listener(move |this, _, _, cx| {
                            this.state.resize_canvas(w.saturating_sub(1), h);
                            cx.notify();
                        })))
                        .child(div().px_1().text_xs().text_color(text_primary()).child(format!("{w}")))
                        .child(action_btn("w-p1", "+1", cx.listener(move |this, _, _, cx| {
                            this.state.resize_canvas(w + 1, h);
                            cx.notify();
                        })))
                        .child(action_btn("w-p10", "+10", cx.listener(move |this, _, _, cx| {
                            this.state.resize_canvas(w + 10, h);
                            cx.notify();
                        }))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().text_xs().text_color(text_muted()).child("H:"))
                        .child(action_btn("h-m10", "-10", cx.listener(move |this, _, _, cx| {
                            this.state.resize_canvas(w, h.saturating_sub(10));
                            cx.notify();
                        })))
                        .child(action_btn("h-m1", "-1", cx.listener(move |this, _, _, cx| {
                            this.state.resize_canvas(w, h.saturating_sub(1));
                            cx.notify();
                        })))
                        .child(div().px_1().text_xs().text_color(text_primary()).child(format!("{h}")))
                        .child(action_btn("h-p1", "+1", cx.listener(move |this, _, _, cx| {
                            this.state.resize_canvas(w, h + 1);
                            cx.notify();
                        })))
                        .child(action_btn("h-p10", "+10", cx.listener(move |this, _, _, cx| {
                            this.state.resize_canvas(w, h + 10);
                            cx.notify();
                        }))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(action_btn("pre-40", "40²", cx.listener(|this, _, _, cx| {
                            this.state.resize_canvas(40, 40);
                            cx.notify();
                        })))
                        .child(action_btn("pre-64", "64²", cx.listener(|this, _, _, cx| {
                            this.state.resize_canvas(64, 64);
                            cx.notify();
                        })))
                        .child(action_btn("pre-100", "100²", cx.listener(|this, _, _, cx| {
                            this.state.resize_canvas(100, 100);
                            cx.notify();
                        })))
                        .child(action_btn("pre-150", "150²", cx.listener(|this, _, _, cx| {
                            this.state.resize_canvas(150, 150);
                            cx.notify();
                        }))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().text_xs().text_color(text_muted()).child("Fabric:"))
                        .child(toggle_pill("ct-14", "14ct", count == 14 && over == 1, cx.listener(|this, _, _, cx| {
                            this.state.set_fabric_count(14, 1);
                            cx.notify();
                        })))
                        .child(toggle_pill("ct-16", "16ct", count == 16 && over == 1, cx.listener(|this, _, _, cx| {
                            this.state.set_fabric_count(16, 1);
                            cx.notify();
                        })))
                        .child(toggle_pill("ct-18", "18ct", count == 18 && over == 1, cx.listener(|this, _, _, cx| {
                            this.state.set_fabric_count(18, 1);
                            cx.notify();
                        })))
                        .child(toggle_pill("ct-28", "28ct/2", count == 28 && over == 2, cx.listener(|this, _, _, cx| {
                            this.state.set_fabric_count(28, 2);
                            cx.notify();
                        })))
                        .child(toggle_pill("ct-32", "32ct/2", count == 32 && over == 2, cx.listener(|this, _, _, cx| {
                            this.state.set_fabric_count(32, 2);
                            cx.notify();
                        }))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .w(px(14.0))
                                .h(px(14.0))
                                .rounded_sm()
                                .bg(rgb_bytes_to_hsla(aida_rgb))
                                .border_1()
                                .border_color(rgb(0x000000)),
                        )
                        .child(toggle_pill(
                            "aida-default-toggle",
                            "Default Aida",
                            st.use_default_aida,
                            cx.listener(|this, _, _, cx| {
                                this.state.toggle_default_aida();
                                cx.notify();
                            }),
                        )),
                ),
        )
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
            "Zoom: {:.0}px/cell • Scroll to zoom • Hold Space + drag (or Right-drag) to pan",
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
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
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
        .child(label.into())
}

fn toggle_pill_icon(
    id: impl Into<SharedString>,
    ic: Icon,
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let fg = if active { accent() } else { text_primary() };
    div()
        .id(id.into())
        .px_2()
        .py_1()
        .rounded_sm()
        .text_xs()
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_2()
        .bg(if active { accent_soft() } else { bg_elevated() })
        .border_1()
        .border_color(if active { accent() } else { border_subtle() })
        .text_color(fg)
        .hover(|s| s.bg(bg_hover()))
        .on_click(on_click)
        .child(render_icon(ic, 13.0, fg))
        .child(label.into())
}
