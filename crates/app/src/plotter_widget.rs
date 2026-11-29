use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};
use egui_plot::{Line, Plot, PlotPoints, Points};
use mathnote_core::{auto_y_bounds, format_axis_tick, sample_plotter, PlotterItem};

pub struct PlotterAction {
    pub drag_delta: Option<Vec2>,
    pub dropped_into_slot: Option<usize>,
    pub delete_requested: bool,
}

pub fn show_plotter_widget(
    ui: &mut egui::Ui,
    plotter: &mut PlotterItem,
    origin: Pos2,
    zoom: f32,
    is_selected: bool,
    is_carrying_equation: bool,
    editing_slot: &mut Option<(u64, usize)>,
) -> PlotterAction {
    let mut action = PlotterAction {
        drag_delta: None,
        dropped_into_slot: None,
        delete_requested: false,
    };

    let width = plotter.width * zoom;
    let height = plotter.height * zoom;
    let box_rect = Rect::from_min_size(origin, Vec2::new(width, height + 54.0));

    let border_color = if is_selected {
        Color32::from_rgb(37, 99, 235)
    } else {
        Color32::from_rgb(17, 24, 39)
    };

    ui.painter().rect_filled(box_rect, egui::CornerRadius::ZERO, Color32::WHITE);
    ui.painter().rect_stroke(
        box_rect,
        egui::CornerRadius::ZERO,
        Stroke::new(if is_selected { 2.0 } else { 1.0 }, border_color),
        egui::StrokeKind::Outside,
    );

    let sampled = sample_plotter(plotter, 260);
    let primary_integral = sampled.curves.iter().find_map(|c| c.integral);

    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(box_rect.shrink(3.0))
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );

    child_ui.horizontal(|ui| {
        let drag_resp = ui.add(egui::Button::new("✥").small());
        if drag_resp.dragged() {
            action.drag_delta = Some(drag_resp.drag_delta() / zoom);
        }

        if ui.small_button("Auto-Y").clicked() {
            let (ym, yx) = auto_y_bounds(&plotter.functions, plotter.x_min, plotter.x_max);
            plotter.y_min = ym;
            plotter.y_max = yx;
        }

        let log_label = format!(
            "{}/{}",
            if plotter.x_log { "log" } else { "lin" },
            if plotter.y_log { "log" } else { "lin" }
        );
        if ui.small_button(log_label).clicked() {
            let state = u8::from(plotter.x_log) + (u8::from(plotter.y_log) * 2);
            let next = (state + 1) % 4;
            plotter.x_log = (next & 1) != 0;
            plotter.y_log = (next & 2) != 0;
            if plotter.x_log && plotter.x_min <= 0.0 {
                plotter.x_min = 0.1;
            }
            if plotter.y_log && plotter.y_min <= 0.0 {
                plotter.y_min = 0.1;
            }
        }

        if ui
            .selectable_label(plotter.show_analysis, "Analysis")
            .clicked()
        {
            plotter.show_analysis = !plotter.show_analysis;
        }

        for (idx, func) in plotter.functions.iter().enumerate() {
            let c = func.color;
            let txt = egui::RichText::new(format!("f{}", idx + 1))
                .color(Color32::from_rgb(c[0], c[1], c[2]));
            let active = editing_slot.is_some_and(|(pid, si)| pid == plotter.id && si == idx);
            if ui.selectable_label(active, txt).clicked() {
                if is_carrying_equation {
                    action.dropped_into_slot = Some(idx);
                } else if active {
                    *editing_slot = None;
                } else {
                    *editing_slot = Some((plotter.id, idx));
                }
            }
        }

        if ui.small_button("×").clicked() {
            action.delete_requested = true;
        }
    });

    if let Some((pid, slot_idx)) = *editing_slot {
        if pid == plotter.id && slot_idx < 3 {
            child_ui.horizontal(|ui| {
                ui.label(format!("f{}(x) =", slot_idx + 1));
                ui.text_edit_singleline(&mut plotter.functions[slot_idx].expr);
            });
        }
    }

    let x_log = plotter.x_log;
    let y_log = plotter.y_log;
    let x_bounds = if x_log {
        (
            plotter.x_min.max(1e-4).log10(),
            plotter.x_max.max(1e-3).log10(),
        )
    } else {
        (plotter.x_min, plotter.x_max)
    };
    let y_bounds = if y_log {
        (
            plotter.y_min.max(1e-4).log10(),
            plotter.y_max.max(1e-3).log10(),
        )
    } else {
        (plotter.y_min, plotter.y_max)
    };

    let plot_h = (height - 20.0).max(110.0);
    Plot::new(("mathnote_plot", plotter.id))
        .height(plot_h)
        .width((width - 8.0).max(160.0))
        .include_x(x_bounds.0)
        .include_x(x_bounds.1.max(x_bounds.0 + 0.1))
        .include_y(y_bounds.0)
        .include_y(y_bounds.1.max(y_bounds.0 + 0.1))
        .x_axis_formatter(move |mark, _range| format_axis_tick(mark.value, x_log))
        .y_axis_formatter(move |mark, _range| format_axis_tick(mark.value, y_log))
        .show(&mut child_ui, |plot_ui| {
            for curve in &sampled.curves {
                let color = Color32::from_rgb(curve.color[0], curve.color[1], curve.color[2]);
                for (seg_idx, seg) in curve.segments.iter().enumerate() {
                    let pts: PlotPoints<'_> = seg.iter().copied().collect();
                    let label = format!("f{}_{}", curve.slot_index + 1, seg_idx);
                    plot_ui.line(Line::new(pts).name(label).color(color).width(1.6));
                }
                if plotter.show_analysis && !curve.extrema.is_empty() {
                    let ext_pts: PlotPoints<'_> = curve
                        .extrema
                        .iter()
                        .map(|p| [p.plot_x, p.plot_y])
                        .collect();
                    plot_ui.points(
                        Points::new(ext_pts)
                            .name(format!("extrema_{}", curve.slot_index))
                            .color(Color32::from_rgb(220, 38, 38))
                            .radius(3.5),
                    );
                }
            }

            if plotter.show_analysis && !sampled.intersections.is_empty() {
                let int_pts: PlotPoints<'_> = sampled
                    .intersections
                    .iter()
                    .map(|p| [p.plot_x, p.plot_y])
                    .collect();
                plot_ui.points(
                    Points::new(int_pts)
                        .name("intersections")
                        .color(Color32::from_rgb(124, 58, 237))
                        .radius(4.0),
                );
            }
        });

    child_ui.horizontal(|ui| {
        if plotter.show_analysis {
            if let Some(int_val) = primary_integral {
                ui.small(format!("Int={int_val:.1}"));
            }
        }
        if is_carrying_equation {
            let drop_resp = ui.small_button("Drop carried equation here");
            if drop_resp.clicked() {
                let empty_slot = plotter
                    .functions
                    .iter()
                    .position(|f| f.expr.trim().is_empty())
                    .unwrap_or(0);
                action.dropped_into_slot = Some(empty_slot);
            }
        }
        let _ = ui.interact(box_rect, egui::Id::new(("plot_bg", plotter.id)), Sense::hover());
    });

    action
}
