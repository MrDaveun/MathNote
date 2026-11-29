use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrokeDash {
    Solid,
    Dashed,
    DashDot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawingKind {
    Freehand,
    Line,
    Arrow,
    Ellipse,
    Rect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawingItem {
    pub id: u64,
    pub kind: DrawingKind,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub points: Vec<(f32, f32)>,
    pub color: [u8; 3],
    pub stroke_width: f32,
    pub dash: StrokeDash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawingBoxShapeKind {
    Line,
    Arrow,
    Rect,
    Ellipse,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawingBoxShape {
    pub kind: DrawingBoxShapeKind,
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub color: [u8; 3],
    pub stroke_width: f32,
    pub dash: StrokeDash,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawingBoxItem {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub origin_x: f32,
    pub origin_y: f32,
    pub unit_scale: f32,
    pub command_text: String,
    pub shapes: Vec<DrawingBoxShape>,
}

pub fn parse_drawing_box_commands(command_string: &str) -> Vec<DrawingBoxShape> {
    let mut shapes: Vec<DrawingBoxShape> = Vec::new();
    let mut cursor_x = 0.0_f32;
    let mut cursor_y = 0.0_f32;
    let mut rotation_deg = 0.0_f32;

    for raw in command_string.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let lower = raw.to_ascii_lowercase();

        if let Some(color) = parse_color_keyword(&lower) {
            if let Some(last) = shapes.last_mut() {
                last.color = color;
            }
            continue;
        }

        if let Some(width) = parse_width_keyword(&lower) {
            if let Some(last) = shapes.last_mut() {
                last.stroke_width = width;
            }
            continue;
        }

        match lower.as_str() {
            "dashdash" | "dashed" => {
                if let Some(last) = shapes.last_mut() {
                    last.dash = StrokeDash::Dashed;
                }
                continue;
            }
            "dashdot" => {
                if let Some(last) = shapes.last_mut() {
                    last.dash = StrokeDash::DashDot;
                }
                continue;
            }
            "solid" => {
                if let Some(last) = shapes.last_mut() {
                    last.dash = StrokeDash::Solid;
                }
                continue;
            }
            "clear" => {
                shapes.clear();
                cursor_x = 0.0;
                cursor_y = 0.0;
                continue;
            }
            _ => {}
        }

        let mut parts = lower
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty());
        let Some(cmd) = parts.next() else {
            continue;
        };
        let nums: Vec<f32> = parts.filter_map(|p| p.parse::<f32>().ok()).collect();

        match cmd {
            "move" => {
                cursor_x = nums.first().copied().unwrap_or(0.0);
                cursor_y = nums.get(1).copied().unwrap_or(0.0);
            }
            "rotate" => {
                rotation_deg = nums.first().copied().unwrap_or(0.0);
            }
            "line" | "vline" => {
                let kind = if cmd == "vline" {
                    DrawingBoxShapeKind::Arrow
                } else {
                    DrawingBoxShapeKind::Line
                };
                if nums.len() >= 4 {
                    shapes.push(DrawingBoxShape {
                        kind,
                        x1: nums[0],
                        y1: nums[1],
                        x2: nums[2],
                        y2: nums[3],
                        color: [17, 24, 39],
                        stroke_width: 1.5,
                        dash: StrokeDash::Solid,
                    });
                    cursor_x = nums[2];
                    cursor_y = nums[3];
                } else if let Some(&len) = nums.first() {
                    let angle_rad = nums.get(1).copied().unwrap_or(rotation_deg).to_radians();
                    let nx = cursor_x + len * angle_rad.cos();
                    let ny = cursor_y + len * angle_rad.sin();
                    shapes.push(DrawingBoxShape {
                        kind,
                        x1: cursor_x,
                        y1: cursor_y,
                        x2: nx,
                        y2: ny,
                        color: [17, 24, 39],
                        stroke_width: 1.5,
                        dash: StrokeDash::Solid,
                    });
                    cursor_x = nx;
                    cursor_y = ny;
                }
            }
            "rect" | "ellipse" => {
                let kind = if cmd == "rect" {
                    DrawingBoxShapeKind::Rect
                } else {
                    DrawingBoxShapeKind::Ellipse
                };
                if nums.len() >= 4 {
                    shapes.push(DrawingBoxShape {
                        kind,
                        x1: nums[0],
                        y1: nums[1],
                        x2: nums[2],
                        y2: nums[3],
                        color: [17, 24, 39],
                        stroke_width: 1.5,
                        dash: StrokeDash::Solid,
                    });
                } else if let Some(&w) = nums.first() {
                    let h = nums.get(1).copied().unwrap_or(w);
                    shapes.push(DrawingBoxShape {
                        kind,
                        x1: cursor_x,
                        y1: cursor_y,
                        x2: cursor_x + w,
                        y2: cursor_y + h,
                        color: [17, 24, 39],
                        stroke_width: 1.5,
                        dash: StrokeDash::Solid,
                    });
                }
            }
            _ => {}
        }
    }

    shapes
}

fn parse_color_keyword(s: &str) -> Option<[u8; 3]> {
    match s {
        "black" => Some([17, 24, 39]),
        "red" => Some([220, 38, 38]),
        "green" => Some([22, 163, 74]),
        "blue" => Some([37, 99, 235]),
        "gray" | "grey" => Some([107, 114, 128]),
        _ => None,
    }
}

fn parse_width_keyword(s: &str) -> Option<f32> {
    match s {
        "hair" => Some(0.8),
        "thin" => Some(1.4),
        "medium" => Some(2.2),
        "thick" => Some(3.6),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multiple_drawing_box_commands_and_modifiers() {
        let shapes = parse_drawing_box_commands(
            "vline 10, 0; red; thick; rect 0, 0, 4, 3; blue; dashdash",
        );
        assert_eq!(shapes.len(), 2);
        assert_eq!(shapes[0].kind, DrawingBoxShapeKind::Arrow);
        assert!((shapes[0].x2 - 10.0).abs() < 1e-4);
        assert_eq!(shapes[0].color, [220, 38, 38]);
        assert!((shapes[0].stroke_width - 3.6).abs() < 1e-4);

        assert_eq!(shapes[1].kind, DrawingBoxShapeKind::Rect);
        assert_eq!(shapes[1].color, [37, 99, 235]);
        assert_eq!(shapes[1].dash, StrokeDash::Dashed);
    }

    #[test]
    fn move_and_clear_update_cursor_and_reset_shapes() {
        let shapes = parse_drawing_box_commands("line 0,0,5,5; clear; move 2,3; rect 4,2",);
        assert_eq!(shapes.len(), 1);
        assert!((shapes[0].x1 - 2.0).abs() < 1e-4);
        assert!((shapes[0].y1 - 3.0).abs() < 1e-4);
        assert!((shapes[0].x2 - 6.0).abs() < 1e-4);
        assert!((shapes[0].y2 - 5.0).abs() < 1e-4);
    }
}
