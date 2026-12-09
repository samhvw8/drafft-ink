//! The bar at the bottom left: undo and redo, grid, background, zoom, centre, fit, snapping. Each
//! control is a command; the toggles read their state from the settings in the model.

use egui::{Align2, Area, Context, Id, Order, Rect, WidgetInfo, pos2, vec2};
use serde_json::json;

use crate::action::Verb;
use crate::chrome::GAP;
use crate::colors;
use crate::icons::Icon;
use crate::state::UiState;
use crate::theme::{MARGIN, TextSize, space};
use crate::widgets::{Ctl, Cx, ScrollDir, panel_frame, scroll_if, section_label, vertical_separator};

/// The icon for a grid style setting value.
pub fn grid_icon(style: &str) -> Icon {
    match style {
        "none" => Icon::GridNone,
        "horizontal_lines" => Icon::GridHorizontal,
        "crosses" => Icon::GridCrosses,
        "dots" => Icon::GridDots,
        _ => Icon::GridLines,
    }
}

/// Draws the bar.
pub fn show(ctx: &Context, cx: &mut Cx<'_>, st: &mut UiState) {
    // The panels around it leave this much of the window width to the bar; past that it scrolls sideways.
    let max_width = (ctx.content_rect().width() - 2.0 * MARGIN - 20.0).max(160.0);
    let area = Area::new(Id::unique("bottom_bar"))
        .anchor(Align2::LEFT_BOTTOM, vec2(MARGIN, -MARGIN))
        .order(Order::Middle)
        .show(ctx, |ui| {
            panel_frame(&cx.pal).show(ui, |ui| {
                if cx.layout.compact {
                    ui.set_max_width(max_width);
                }
                scroll_if(ui, cx.layout.compact, ScrollDir::Horizontal, "bottom_scroll", 0.0, |ui| {
                    bar(ui, cx, st);
                });
            });
        });
    st.chrome.bottom_bar = Some(area.response.rect);
    zoom_popover(ctx, cx, st);
}

/// The controls in a row. [`show`] puts them in a floating card; the top strip's right slot can hold them too.
pub(super) fn bar(ui: &mut egui::Ui, cx: &mut Cx<'_>, st: &mut UiState) {
    let side = cx.layout.small_side();
    let divider = side - 2.0 * space::SM;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(space::SM, 0.0);
        cx.icon_button(ui, &Ctl::new("history.undo"), Icon::Undo, side);
        cx.icon_button(ui, &Ctl::new("history.redo"), Icon::Redo, side);
        vertical_separator(ui, &cx.pal, divider);
        let grid = cx.model.setting_str("view.grid_style").unwrap_or("lines").to_owned();
        let ctl = Ctl::new("settings.cycle").args(json!({ "key": "view.grid_style" }));
        cx.icon_button(ui, &ctl, grid_icon(&grid), side);
        background_button(ui, cx, st, side);
        vertical_separator(ui, &cx.pal, divider);
        zoom_group(ui, cx, st, side);
        vertical_separator(ui, &cx.pal, divider);
        for (icon, key, label) in [
            (Icon::SnapGrid, "snap.grid", "Snap to grid"),
            (Icon::SnapShapes, "snap.smart_guides", "Smart guides"),
            (Icon::SnapAngle, "snap.angle", "Angle snap"),
            (Icon::BindArrow, "arrow.binding", "Attach arrows to shapes"),
        ] {
            let on = cx.model.setting_bool(key);
            let ctl = Ctl::new("settings.toggle").args(json!({ "key": key })).label(label).selected(on);
            cx.icon_button(ui, &ctl, icon, side);
        }
    });
}

fn background_button(ui: &mut egui::Ui, cx: &mut Cx<'_>, st: &UiState, side: f32) {
    let pal = cx.pal;
    // The page as the canvas draws it in this theme.
    let colour = colors::displayed(&cx.model.background, pal.dark);
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), egui::Sense::click());
    let open = st.color_popover == Some(crate::state::ColorTarget::Background);
    if ui.is_rect_visible(rect) {
        crate::widgets::paint_swatch(
            ui.painter(),
            rect.center(),
            side * 0.29,
            colour,
            open,
            resp.hovered(),
            &pal,
            true,
        );
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Background colour"));
    crate::surfaces::color::remember_anchor_in(ui, crate::surfaces::color::PopoverKey::Background, rect);
    if resp.on_hover_text("Background colour").clicked() {
        cx.verb(Verb::OpenColorBackground);
    }
}

fn zoom_group(ui: &mut egui::Ui, cx: &mut Cx<'_>, st: &mut UiState, side: f32) {
    cx.icon_button(ui, &Ctl::new("view.zoom_out"), Icon::Minus, side);
    let percent = format!("{}%", cx.model.zoom_percent.round());
    cx.toggle_button(ui, &Ctl::new("view.zoom_reset").label("Reset zoom to 100%"), &percent);
    cx.icon_button(ui, &Ctl::new("view.zoom_in"), Icon::Plus, side);
    let resp = cx.local_button(ui, Icon::Settings, side, "Zoom & trackpad speed", st.zoom_popover_open);
    if !ui.is_sizing_pass() {
        ui.ctx().data_mut(|d| d.insert_temp(Id::unique("zoom_popover_anchor"), resp.rect));
    }
    if resp.clicked() {
        let next = !st.zoom_popover_open;
        st.close_overlays();
        st.zoom_popover_open = next;
    }
    let centre = Ctl::new("view.center").args(json!({ "on": "origin" })).label("Centre the canvas at the origin");
    cx.icon_button(ui, &centre, Icon::Center, side);
    let fit = Ctl::new("view.zoom_to_fit").args(json!({ "scope": "auto" })).label("Zoom to fit");
    cx.icon_button(ui, &fit, Icon::ZoomFit, side);
}

fn format_speed(v: f64) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    if (rounded.fract()).abs() < 1e-6 {
        format!("{}x", rounded as i64)
    } else {
        format!("{rounded}x")
    }
}

fn zoom_popover(ctx: &Context, cx: &mut Cx<'_>, st: &mut UiState) {
    if !st.zoom_popover_open {
        return;
    }
    let pal = cx.pal;
    let screen = ctx.content_rect();
    let anchor = ctx.data(|d| d.get_temp::<Rect>(Id::unique("zoom_popover_anchor")));
    let pos = match anchor {
        Some(r) if r.is_positive() => r.left_top() - vec2(0.0, GAP),
        _ => pos2(screen.left() + MARGIN, st.chrome.above_bottom_left(screen) - GAP),
    };
    let area = Area::new(Id::unique("zoom_popover"))
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(pos)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            panel_frame(&pal).show(ui, |ui| {
                ui.set_width(236.0);
                let speed = cx.model.setting_f64("input.zoom_speed").unwrap_or(3.0).clamp(0.25, 10.0);
                ui.horizontal(|ui| {
                    section_label(ui, &pal, "Zoom & trackpad");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format_speed(speed))
                                .font(TextSize::Caption.font())
                                .color(pal.accent),
                        );
                    });
                });
                ui.add_space(4.0);
                let mut val = speed as f32;
                let visuals = ui.visuals_mut();
                visuals.widgets.inactive.bg_fill = pal.border;
                visuals.widgets.hovered.bg_fill = pal.border;
                visuals.widgets.active.bg_fill = pal.border;
                visuals.selection.bg_fill = pal.accent;
                visuals.slider_trailing_fill = true;
                ui.spacing_mut().slider_width = 220.0;
                let slider = ui.add(egui::Slider::new(&mut val, 0.25..=10.0).step_by(0.25).show_value(false));
                let snapped = (f64::from(val) * 4.0).round() / 4.0;
                slider.widget_info(|| WidgetInfo::slider(true, snapped, "Zoom speed"));
                if slider.changed() && !ui.is_sizing_pass() {
                    cx.run("settings.set", json!({ "key": "input.zoom_speed", "value": snapped }));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(space::SM, 0.0);
                    for preset in [1.0_f64, 3.0, 5.0, 8.0] {
                        let selected = (speed - preset).abs() < 0.05;
                        let label = format!("{}x", preset as i64);
                        let ctl = Ctl::new("settings.set")
                            .args(json!({ "key": "input.zoom_speed", "value": preset }))
                            .label(format!("Zoom speed: {label}"))
                            .selected(selected);
                        cx.toggle_button(ui, &ctl, &label);
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for (label, key) in [("Scroll zooms (Figma)", "input.wheel_zooms"), ("Invert zoom", "input.invert_zoom")] {
                        let on = cx.model.setting_bool(key);
                        let ctl = Ctl::new("settings.toggle").args(json!({ "key": key })).label(label).selected(on);
                        cx.toggle_button(ui, &ctl, label);
                    }
                });
            });
        });

    let btn = anchor.unwrap_or(Rect::NOTHING);
    let outside = ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !btn.contains(p))
    });
    if outside {
        st.zoom_popover_open = false;
    }
}
