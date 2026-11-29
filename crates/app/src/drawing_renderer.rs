use egui::{Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use mathnote_core::{
    parse_drawing_box_commands, DrawingBoxItem, DrawingBoxShapeKind, DrawingItem, DrawingKind,
    StrokeDash,
};

pub fn paint_drawing_item(
    painter: &Painter,
    item: &DrawingItem,
    sheet_min: Pos2,
    zoom: f32,
    is_selected: bool,
    is_hovered: bool,
) {
    let color = if is_selected || is_hovered {
        Color32::from_rgb(37, 99, 235)
    } else {
        Color32::from_rgb(item.color[0], item.color[1], item.color[2])
    };
    let stroke = Stroke::new((item.stroke_width * zoom).max(1.0), color);
    let ox = sheet_min.x + item.x * zoom;
    let oy = sheet_min.y + item.y * zoom;

    match item.kind {
        DrawingKind::Freehand => {
            if item.points.len() >= 2 {
                let pts: Vec<Pos2> = item
                    .points
                    .iter()
                    .map(|(px, py)| Pos2::new(ox + px * zoom, oy + py * zoom))
                    .collect();
                painter.add(Shape::line(pts, stroke));
            }
        }
        DrawingKind::Line => {
            if item.points.len() >= 2 {
                let p0 = Pos2::new(ox + item.points[0].0 * zoom, oy + item.points[0].1 * zoom);
                let p1 = Pos2::new(ox + item.points[1].0 * zoom, oy + item.points[1].1 * zoom);
                paint_styled_segment(painter, p0, p1, stroke, item.dash);
            }
        }
        DrawingKind::Arrow => {
            if item.points.len() >= 2 {
                let p0 = Pos2::new(ox + item.points[0].0 * zoom, oy + item.points[0].1 * zoom);
                let p1 = Pos2::new(ox + item.points[1].0 * zoom, oy + item.points[1].1 * zoom);
                paint_styled_segment(painter, p0, p1, stroke, item.dash);
                paint_arrowhead(painter, p0, p1, stroke);
            }
        }
        DrawingKind::Rect => {
            let rect = Rect::from_min_size(
                Pos2::new(ox, oy),
                Vec2::new(item.width * zoom, item.height * zoom),
            );
            painter.rect_stroke(
                rect,
                egui::CornerRadius::ZERO,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        DrawingKind::Ellipse => {
            let center = Pos2::new(
                ox + item.width * 0.5 * zoom,
                oy + item.height * 0.5 * zoom,
            );
            let rx = (item.width * 0.5 * zoom).max(1.0);
            let ry = (item.height * 0.5 * zoom).max(1.0);
            let steps = 36;
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let ang = (i as f32 / steps as f32) * std::f32::consts::TAU;
                pts.push(Pos2::new(
                    center.x + rx * ang.cos(),
                    center.y + ry * ang.sin(),
                ));
            }
            painter.add(Shape::line(pts, stroke));
        }
    }

    if is_selected {
        let sel_rect = Rect::from_min_size(
            Pos2::new(ox, oy),
            Vec2::new(item.width.max(10.0) * zoom, item.height.max(10.0) * zoom),
        )
        .expand(4.0);
        painter.rect_stroke(
            sel_rect,
            egui::CornerRadius::ZERO,
            Stroke::new(1.0, Color32::from_rgb(59, 130, 246)),
            egui::StrokeKind::Outside,
        );
    }
}

pub fn show_drawing_box_widget(
    ui: &mut egui::Ui,
    box_item: &mut DrawingBoxItem,
    origin: Pos2,
    zoom: f32,
    is_selected: bool,
    show_cmd_bar: &mut Option<u64>,
) -> Option<Vec2> {
    let mut drag_delta = None;
    let w = box_item.width * zoom;
    let h = box_item.height * zoom;
    let rect = Rect::from_min_size(origin, Vec2::new(w, h));
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, egui::CornerRadius::ZERO, Color32::from_rgb(252, 253, 255));
    painter.rect_stroke(
        rect,
        egui::CornerRadius::ZERO,
        Stroke::new(
            if is_selected { 2.0 } else { 1.0 },
            if is_selected {
                Color32::from_rgb(37, 99, 235)
            } else {
                Color32::from_rgb(148, 163, 184)
            },
        ),
        egui::StrokeKind::Outside,
    );

    // Grid & axes
    let ox = origin.x + box_item.origin_x * zoom;
    let oy = origin.y + box_item.origin_y * zoom;
    let step = (box_item.unit_scale * zoom).max(6.0);
    let grid_stroke = Stroke::new(1.0, Color32::from_rgb(241, 245, 249));

    let mut gx = ox;
    while gx <= rect.max.x {
        painter.line_segment([Pos2::new(gx, rect.min.y), Pos2::new(gx, rect.max.y)], grid_stroke);
        gx += step;
    }
    let mut gx_l = ox - step;
    while gx_l >= rect.min.x {
        painter.line_segment(
            [Pos2::new(gx_l, rect.min.y), Pos2::new(gx_l, rect.max.y)],
            grid_stroke,
        );
        gx_l -= step;
    }
    let mut gy = oy;
    while gy <= rect.max.y {
        painter.line_segment(
            [Pos2::new(rect.min.x, gy), Pos2::new(rect.max.x, gy)],
            grid_stroke,
        );
        gy += step;
    }
    let mut gy_u = oy - step;
    while gy_u >= rect.min.y {
        painter.line_segment(
            [Pos2::new(rect.min.x, gy_u), Pos2::new(rect.max.x, gy_u)],
            grid_stroke,
        );
        gy_u -= step;
    }

    let axis_stroke = Stroke::new(1.0, Color32::from_rgb(203, 213, 225));
    if oy >= rect.min.y && oy <= rect.max.y {
        painter.line_segment([Pos2::new(rect.min.x, oy), Pos2::new(rect.max.x, oy)], axis_stroke);
    }
    if ox >= rect.min.x && ox <= rect.max.x {
        painter.line_segment([Pos2::new(ox, rect.min.y), Pos2::new(ox, rect.max.y)], axis_stroke);
    }
    painter.circle_filled(Pos2::new(ox, oy), 2.5, Color32::from_rgb(239, 68, 68));

    // Shapes inside DrawingBox
    let unit = box_item.unit_scale * zoom;
    for sh in &box_item.shapes {
        let p1 = Pos2::new(ox + sh.x1 * unit, oy - sh.y1 * unit);
        let p2 = Pos2::new(ox + sh.x2 * unit, oy - sh.y2 * unit);
        let stroke = Stroke::new(
            (sh.stroke_width * zoom).max(1.0),
            Color32::from_rgb(sh.color[0], sh.color[1], sh.color[2]),
        );
        match sh.kind {
            DrawingBoxShapeKind::Line => paint_styled_segment(&painter, p1, p2, stroke, sh.dash),
            DrawingBoxShapeKind::Arrow => {
                paint_styled_segment(&painter, p1, p2, stroke, sh.dash);
                paint_arrowhead(&painter, p1, p2, stroke);
            }
            DrawingBoxShapeKind::Rect => {
                let r = Rect::from_two_pos(p1, p2);
                painter.rect_stroke(r, egui::CornerRadius::ZERO, stroke, egui::StrokeKind::Middle);
            }
            DrawingBoxShapeKind::Ellipse => {
                let r = Rect::from_two_pos(p1, p2);
                let c = r.center();
                let rx = (r.width() * 0.5).max(1.0);
                let ry = (r.height() * 0.5).max(1.0);
                let pts: Vec<Pos2> = (0..=32)
                    .map(|i| {
                        let a = (i as f32 / 32.0) * std::f32::consts::TAU;
                        Pos2::new(c.x + rx * a.cos(), c.y + ry * a.sin())
                    })
                    .collect();
                painter.add(Shape::line(pts, stroke));
            }
        }
    }

    // Top-left controls overlay
    let mut overlay = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(4.0))
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    overlay.horizontal(|ui| {
        let drag_resp = ui.add(egui::Button::new("✥").small());
        if drag_resp.dragged() {
            drag_delta = Some(drag_resp.drag_delta() / zoom);
        }
        let cmd_open = *show_cmd_bar == Some(box_item.id);
        if ui.selectable_label(cmd_open, ">").clicked() {
            *show_cmd_bar = if cmd_open { None } else { Some(box_item.id) };
        }
    });

    if *show_cmd_bar == Some(box_item.id) {
        overlay.horizontal(|ui| {
            let resp = ui.text_edit_singleline(&mut box_item.command_text);
            if ui.small_button("Run").clicked()
                || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                box_item.shapes = parse_drawing_box_commands(&box_item.command_text);
            }
        });
    }

    let _ = ui.interact(rect, egui::Id::new(("drawbox_bg", box_item.id)), Sense::hover());
    drag_delta
}

fn paint_styled_segment(painter: &Painter, p0: Pos2, p1: Pos2, stroke: Stroke, dash: StrokeDash) {
    match dash {
        StrokeDash::Solid => {
            painter.line_segment([p0, p1], stroke);
        }
        StrokeDash::Dashed | StrokeDash::DashDot => {
            let delta = p1 - p0;
            let len = delta.length();
            if len < 1.0 {
                return;
            }
            let dir = delta / len;
            let dash_len = if dash == StrokeDash::Dashed { 7.0 } else { 9.0 };
            let gap_len = 4.0;
            let mut d = 0.0_f32;
            while d < len {
                let end = (d + dash_len).min(len);
                painter.line_segment([p0 + dir * d, p0 + dir * end], stroke);
                d += dash_len + gap_len;
            }
        }
    }
}

fn paint_arrowhead(painter: &Painter, p0: Pos2, p1: Pos2, stroke: Stroke) {
    let dir = p1 - p0;
    let len = dir.length();
    if len < 2.0 {
        return;
    }
    let u = dir / len;
    let perp = Vec2::new(-u.y, u.x);
    let tip = p1;
    let wing = 9.0;
    let back = tip - u * wing;
    painter.add(Shape::line(
        vec![back + perp * (wing * 0.45), tip, back - perp * (wing * 0.45)],
        stroke,
    ));
}
