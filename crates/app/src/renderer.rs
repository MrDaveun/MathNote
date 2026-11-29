use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Painter, Pos2, Shape, Stroke};
use mathnote_core::{DrawPrimitive, LayoutBox};

pub fn paint_layout_box(
    painter: &Painter,
    origin: Pos2,
    layout: &LayoutBox,
    zoom: f32,
    color: Color32,
) {
    for prim in &layout.primitives {
        match prim {
            DrawPrimitive::Text {
                x,
                y,
                text,
                font_size,
                italic,
            } => {
                let mut job = LayoutJob::default();
                job.append(
                    text,
                    0.0,
                    TextFormat {
                        font_id: FontId::proportional(*font_size * zoom),
                        color,
                        italics: *italic,
                        ..Default::default()
                    },
                );
                let galley = painter.layout_job(job);
                painter.galley(
                    Pos2::new(origin.x + *x * zoom, origin.y + *y * zoom),
                    galley,
                    color,
                );
            }
            DrawPrimitive::Line {
                x1,
                y1,
                x2,
                y2,
                thickness,
            } => {
                painter.line_segment(
                    [
                        Pos2::new(origin.x + *x1 * zoom, origin.y + *y1 * zoom),
                        Pos2::new(origin.x + *x2 * zoom, origin.y + *y2 * zoom),
                    ],
                    Stroke::new((*thickness * zoom).max(1.0), color),
                );
            }
            DrawPrimitive::StretchableBracket {
                x,
                y_top,
                y_bottom,
                width,
                kind,
                thickness,
            } => {
                paint_bracket(
                    painter,
                    origin,
                    *x * zoom,
                    *y_top * zoom,
                    *y_bottom * zoom,
                    *width * zoom,
                    *kind,
                    Stroke::new((*thickness * zoom).max(1.0), color),
                );
            }
            DrawPrimitive::RadicalSign {
                x,
                y_top,
                y_bottom,
                hook_width,
                radicand_width,
                thickness,
            } => {
                let stroke = Stroke::new((*thickness * zoom).max(1.0), color);
                let sx = origin.x + *x * zoom;
                let top = origin.y + *y_top * zoom;
                let bot = origin.y + *y_bottom * zoom;
                let hw = *hook_width * zoom;
                let rw = *radicand_width * zoom;
                let mid_y = top + (bot - top) * 0.58;

                let pts = vec![
                    Pos2::new(sx, mid_y),
                    Pos2::new(sx + hw * 0.28, mid_y - (bot - top) * 0.06),
                    Pos2::new(sx + hw * 0.55, bot),
                    Pos2::new(sx + hw, top),
                    Pos2::new(sx + hw + rw, top),
                ];
                painter.add(Shape::line(pts, stroke));
            }
            DrawPrimitive::IntegralSign {
                x,
                y_top,
                y_bottom,
                width,
                thickness,
            } => {
                let stroke = Stroke::new((*thickness * zoom).max(1.2), color);
                let sx = origin.x + *x * zoom;
                let top = origin.y + *y_top * zoom;
                let bot = origin.y + *y_bottom * zoom;
                let w = *width * zoom;
                let h = bot - top;

                let pts = vec![
                    Pos2::new(sx + w * 0.92, top + h * 0.06),
                    Pos2::new(sx + w * 0.72, top),
                    Pos2::new(sx + w * 0.54, top + h * 0.14),
                    Pos2::new(sx + w * 0.46, top + h * 0.86),
                    Pos2::new(sx + w * 0.28, bot),
                    Pos2::new(sx + w * 0.08, bot - h * 0.06),
                ];
                painter.add(Shape::line(pts, stroke));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_bracket(
    painter: &Painter,
    origin: Pos2,
    x: f32,
    y_top: f32,
    y_bottom: f32,
    width: f32,
    kind: char,
    stroke: Stroke,
) {
    let sx = origin.x + x;
    let top = origin.y + y_top;
    let bot = origin.y + y_bottom;
    let h = (bot - top).max(1.0);

    match kind {
        '(' | ')' => {
            let steps = 12;
            let mut pts = Vec::with_capacity(steps + 1);
            let dir = if kind == '(' { 1.0 } else { -1.0 };
            let cx = if kind == '(' { sx + width * 0.85 } else { sx + width * 0.15 };
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let curve = 4.0 * t * (1.0 - t);
                let px = cx - dir * width * 0.7 * curve;
                let py = top + t * h;
                pts.push(Pos2::new(px, py));
            }
            painter.add(Shape::line(pts, stroke));
        }
        '[' | ']' => {
            let edge_x = if kind == '[' { sx + width * 0.2 } else { sx + width * 0.8 };
            let arm_x = if kind == '[' { sx + width * 0.85 } else { sx + width * 0.15 };
            let pts = vec![
                Pos2::new(arm_x, top),
                Pos2::new(edge_x, top),
                Pos2::new(edge_x, bot),
                Pos2::new(arm_x, bot),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        '|' => {
            let cx = sx + width * 0.5;
            painter.line_segment([Pos2::new(cx, top), Pos2::new(cx, bot)], stroke);
        }
        _ => {
            let mid_y = (top + bot) * 0.5;
            let arm = width * 0.45;
            let cx = sx + width * 0.5;
            let pts = vec![
                Pos2::new(cx + arm, top),
                Pos2::new(cx, top + h * 0.12),
                Pos2::new(cx, mid_y - h * 0.08),
                Pos2::new(cx - arm, mid_y),
                Pos2::new(cx, mid_y + h * 0.08),
                Pos2::new(cx, bot - h * 0.12),
                Pos2::new(cx + arm, bot),
            ];
            painter.add(Shape::line(pts, stroke));
        }
    }
}
