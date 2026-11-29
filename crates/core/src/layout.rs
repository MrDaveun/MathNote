use crate::ast::{BigOpKind, ExprNode};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

pub trait TextMeasure {
    fn measure(&self, text: &str, font_size: f32, italic: bool) -> Size;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MockFixedTextMeasure;

impl TextMeasure for MockFixedTextMeasure {
    fn measure(&self, text: &str, font_size: f32, _italic: bool) -> Size {
        let chars = text.chars().count() as f32;
        Size {
            width: chars * font_size * 0.55,
            height: font_size * 1.2,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawPrimitive {
    Text {
        x: f32,
        y: f32,
        text: String,
        font_size: f32,
        italic: bool,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        thickness: f32,
    },
    StretchableBracket {
        x: f32,
        y_top: f32,
        y_bottom: f32,
        width: f32,
        kind: char,
        thickness: f32,
    },
    RadicalSign {
        x: f32,
        y_top: f32,
        y_bottom: f32,
        hook_width: f32,
        radicand_width: f32,
        thickness: f32,
    },
    IntegralSign {
        x: f32,
        y_top: f32,
        y_bottom: f32,
        width: f32,
        thickness: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutBox {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub primitives: Vec<DrawPrimitive>,
}

impl LayoutBox {
    pub fn height(&self) -> f32 {
        self.ascent + self.descent
    }

    fn translate(&mut self, dx: f32, dy: f32) {
        for prim in &mut self.primitives {
            match prim {
                DrawPrimitive::Text { x, y, .. } => {
                    *x += dx;
                    *y += dy;
                }
                DrawPrimitive::Line { x1, y1, x2, y2, .. } => {
                    *x1 += dx;
                    *y1 += dy;
                    *x2 += dx;
                    *y2 += dy;
                }
                DrawPrimitive::StretchableBracket {
                    x, y_top, y_bottom, ..
                } => {
                    *x += dx;
                    *y_top += dy;
                    *y_bottom += dy;
                }
                DrawPrimitive::RadicalSign {
                    x, y_top, y_bottom, ..
                } => {
                    *x += dx;
                    *y_top += dy;
                    *y_bottom += dy;
                }
                DrawPrimitive::IntegralSign {
                    x, y_top, y_bottom, ..
                } => {
                    *x += dx;
                    *y_top += dy;
                    *y_bottom += dy;
                }
            }
        }
    }
}

pub fn layout_expr(node: &ExprNode, font_size: f32, measure: &dyn TextMeasure) -> LayoutBox {
    match node {
        ExprNode::Text(s) => layout_text_lines(s, font_size, measure),
        ExprNode::Number(s) => layout_token(s, font_size, false, measure),
        ExprNode::Symbol(s) => {
            let italic = s.chars().all(|c| c.is_ascii_alphabetic());
            layout_token(s, font_size, italic, measure)
        }
        ExprNode::Operator(op) => {
            let padded = format!(" {op} ");
            layout_token(&padded, font_size, false, measure)
        }
        ExprNode::Sequence(items) => {
            if items.is_empty() {
                return layout_token("□", font_size, false, measure);
            }
            let mut cursor_x = 0.0_f32;
            let mut max_ascent = font_size * 0.65;
            let mut max_descent = font_size * 0.25;
            let mut children = Vec::with_capacity(items.len());

            for item in items {
                let child = layout_expr(item, font_size, measure);
                max_ascent = max_ascent.max(child.ascent);
                max_descent = max_descent.max(child.descent);
                children.push((cursor_x, child));
                cursor_x += children.last().map_or(0.0, |(_, c)| c.width) + font_size * 0.04;
            }

            let total_width = (cursor_x - font_size * 0.04).max(0.0);
            let mut primitives = Vec::new();
            for (x_off, mut child) in children {
                child.translate(x_off, max_ascent - child.ascent);
                primitives.extend(child.primitives);
            }

            LayoutBox {
                width: total_width,
                ascent: max_ascent,
                descent: max_descent,
                primitives,
            }
        }
        ExprNode::Fraction { num, den } => {
            let child_size = (font_size * 0.82).max(11.0);
            let mut num_box = layout_expr(num, child_size, measure);
            let mut den_box = layout_expr(den, child_size, measure);
            let pad_x = font_size * 0.16;
            let gap_y = font_size * 0.14;
            let bar_thickness = (font_size * 0.06).max(1.2);
            let width = num_box.width.max(den_box.width) + pad_x * 2.0;

            let num_x = (width - num_box.width) * 0.5;
            let den_x = (width - den_box.width) * 0.5;
            let bar_y = num_box.height() + gap_y;
            let den_y = bar_y + bar_thickness + gap_y;

            let den_h = den_box.height();
            num_box.translate(num_x, 0.0);
            den_box.translate(den_x, den_y);

            let mut primitives = Vec::new();
            primitives.extend(num_box.primitives);
            primitives.push(DrawPrimitive::Line {
                x1: 0.0,
                y1: bar_y,
                x2: width,
                y2: bar_y,
                thickness: bar_thickness,
            });
            primitives.extend(den_box.primitives);

            // Center fraction bar around the math axis (~0.35 * font_size above baseline)
            let axis_above_baseline = font_size * 0.35;
            let ascent = bar_y + axis_above_baseline;
            let total_h = den_y + den_h;
            let descent = (total_h - ascent).max(font_size * 0.25);

            LayoutBox {
                width,
                ascent,
                descent,
                primitives,
            }
        }
        ExprNode::Root { index, radicand } => {
            let mut inner = layout_expr(radicand, font_size, measure);
            let hook_width = font_size * 0.55;
            let top_pad = font_size * 0.18;
            let thickness = (font_size * 0.06).max(1.2);

            let idx_box_opt = index
                .as_ref()
                .map(|idx_node| layout_expr(idx_node, (font_size * 0.58).max(9.0), measure));
            let left_extra = idx_box_opt
                .as_ref()
                .map_or(0.0, |b| (b.width - hook_width * 0.45).max(0.0));

            let rad_x = left_extra + hook_width;
            inner.translate(rad_x, top_pad);
            let total_h = top_pad + inner.height();

            let mut primitives = Vec::new();
            if let Some(mut idx_box) = idx_box_opt {
                idx_box.translate(0.0, top_pad * 0.5);
                primitives.extend(idx_box.primitives);
            }
            primitives.push(DrawPrimitive::RadicalSign {
                x: left_extra,
                y_top: top_pad * 0.45,
                y_bottom: total_h,
                hook_width,
                radicand_width: inner.width + font_size * 0.12,
                thickness,
            });
            primitives.extend(inner.primitives);

            LayoutBox {
                width: rad_x + inner.width + font_size * 0.12,
                ascent: top_pad + inner.ascent,
                descent: inner.descent,
                primitives,
            }
        }
        ExprNode::Power { base, exp } => {
            let mut base_box = layout_expr(base, font_size, measure);
            let mut exp_box = layout_expr(exp, (font_size * 0.66).max(10.0), measure);
            let shift_up = base_box.ascent * 0.55;
            let exp_y = (base_box.ascent - shift_up - exp_box.height() * 0.65).max(0.0);
            let base_y = (exp_box.height() * 0.65 + shift_up - base_box.ascent).max(0.0);

            base_box.translate(0.0, base_y);
            exp_box.translate(base_box.width + 1.0, exp_y);

            let width = base_box.width + 1.0 + exp_box.width;
            let ascent = base_y + base_box.ascent;
            let descent = base_box.descent;
            let mut primitives = base_box.primitives;
            primitives.extend(exp_box.primitives);

            LayoutBox {
                width,
                ascent,
                descent,
                primitives,
            }
        }
        ExprNode::Index { base, sub } => {
            let base_box = layout_expr(base, font_size, measure);
            let mut sub_box = layout_expr(sub, (font_size * 0.66).max(10.0), measure);
            let sub_y = base_box.ascent + base_box.descent * 0.25 - sub_box.ascent * 0.4;
            sub_box.translate(base_box.width + 1.0, sub_y);

            let total_h = (sub_y + sub_box.height()).max(base_box.height());
            let mut primitives = base_box.primitives;
            primitives.extend(sub_box.primitives);

            LayoutBox {
                width: base_box.width + 1.0 + sub_box.width,
                ascent: base_box.ascent,
                descent: (total_h - base_box.ascent).max(base_box.descent),
                primitives,
            }
        }
        ExprNode::Bracket { left, right, inner } => {
            let mut inner_box = layout_expr(inner, font_size, measure);
            let br_width = font_size * 0.36;
            let thickness = (font_size * 0.06).max(1.2);
            let total_h = inner_box.height().max(font_size * 1.1);
            let gap = font_size * 0.08;

            inner_box.translate(br_width + gap, 0.0);
            let right_x = br_width + gap + inner_box.width + gap;

            let mut primitives = Vec::new();
            primitives.push(DrawPrimitive::StretchableBracket {
                x: 0.0,
                y_top: 0.0,
                y_bottom: total_h,
                width: br_width,
                kind: *left,
                thickness,
            });
            primitives.extend(inner_box.primitives);
            primitives.push(DrawPrimitive::StretchableBracket {
                x: right_x,
                y_top: 0.0,
                y_bottom: total_h,
                width: br_width,
                kind: *right,
                thickness,
            });

            LayoutBox {
                width: right_x + br_width,
                ascent: inner_box.ascent,
                descent: inner_box.descent,
                primitives,
            }
        }
        ExprNode::BigOp {
            kind,
            lower,
            upper,
            body,
        } => {
            let script_size = (font_size * 0.62).max(10.0);
            let upper_box = upper
                .as_ref()
                .map(|u| layout_expr(u, script_size, measure));
            let lower_box = lower
                .as_ref()
                .map(|l| layout_expr(l, script_size, measure));

            let op_h = font_size * 1.55;
            let op_w = font_size * 0.85;
            let gap = font_size * 0.1;

            let upper_h = upper_box.as_ref().map_or(0.0, |b| b.height() + gap);
            let lower_h = lower_box.as_ref().map_or(0.0, |b| b.height() + gap);
            let col_w = op_w
                .max(upper_box.as_ref().map_or(0.0, |b| b.width))
                .max(lower_box.as_ref().map_or(0.0, |b| b.width));

            let mut primitives = Vec::new();
            if let Some(mut ub) = upper_box {
                ub.translate((col_w - ub.width) * 0.5, 0.0);
                primitives.extend(ub.primitives);
            }

            let op_y_top = upper_h;
            let op_y_bottom = op_y_top + op_h;

            match kind {
                BigOpKind::Integral => {
                    primitives.push(DrawPrimitive::IntegralSign {
                        x: (col_w - op_w * 0.65) * 0.5,
                        y_top: op_y_top,
                        y_bottom: op_y_bottom,
                        width: op_w * 0.65,
                        thickness: (font_size * 0.07).max(1.4),
                    });
                }
                BigOpKind::Sum | BigOpKind::Product => {
                    let sym = if *kind == BigOpKind::Sum { "∑" } else { "∏" };
                    let big_size = font_size * 1.45;
                    let sz = measure.measure(sym, big_size, false);
                    primitives.push(DrawPrimitive::Text {
                        x: (col_w - sz.width) * 0.5,
                        y: op_y_top,
                        text: sym.to_string(),
                        font_size: big_size,
                        italic: false,
                    });
                }
            }

            if let Some(mut lb) = lower_box {
                lb.translate((col_w - lb.width) * 0.5, op_y_bottom + gap);
                primitives.extend(lb.primitives);
            }

            let mut body_x = col_w;
            let mut total_w = col_w;
            let mut ascent = op_y_top + op_h * 0.65;
            let mut descent = op_h * 0.35 + lower_h;

            if !body.is_empty() {
                body_x += font_size * 0.2;
                let mut body_box = layout_expr(body, font_size, measure);
                let body_y = (ascent - body_box.ascent).max(0.0);
                body_box.translate(body_x, body_y);
                ascent = ascent.max(body_y + body_box.ascent);
                descent = descent.max(body_box.descent);
                total_w = body_x + body_box.width;
                primitives.extend(body_box.primitives);
            }

            LayoutBox {
                width: total_w,
                ascent,
                descent,
                primitives,
            }
        }
    }
}

fn layout_token(text: &str, font_size: f32, italic: bool, measure: &dyn TextMeasure) -> LayoutBox {
    let sz = measure.measure(text, font_size, italic);
    let ascent = sz.height * 0.78;
    let descent = sz.height * 0.22;
    LayoutBox {
        width: sz.width,
        ascent,
        descent,
        primitives: vec![DrawPrimitive::Text {
            x: 0.0,
            y: 0.0,
            text: text.to_string(),
            font_size,
            italic,
        }],
    }
}

fn layout_text_lines(text: &str, font_size: f32, measure: &dyn TextMeasure) -> LayoutBox {
    let mut y = 0.0_f32;
    let mut max_w = 0.0_f32;
    let mut primitives = Vec::new();
    let line_gap = font_size * 0.25;

    for line in text.split('\n') {
        let sz = measure.measure(if line.is_empty() { " " } else { line }, font_size, false);
        primitives.push(DrawPrimitive::Text {
            x: 0.0,
            y,
            text: line.to_string(),
            font_size,
            italic: false,
        });
        max_w = max_w.max(sz.width);
        y += sz.height + line_gap;
    }

    let total_h = (y - line_gap).max(font_size * 1.2);
    LayoutBox {
        width: max_w,
        ascent: font_size * 0.85,
        descent: (total_h - font_size * 0.85).max(0.0),
        primitives,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcuts::parse_math_source;

    #[test]
    fn fraction_layout_has_bar_and_is_taller_than_single_line() {
        let measure = MockFixedTextMeasure;
        let frac = parse_math_source("\\frac{a}{b}", true);
        let single = parse_math_source("a", true);

        let frac_box = layout_expr(&frac, 20.0, &measure);
        let single_box = layout_expr(&single, 20.0, &measure);

        assert!(frac_box.height() > single_box.height());
        assert!(frac_box
            .primitives
            .iter()
            .any(|p| matches!(p, DrawPrimitive::Line { .. })));
    }

    #[test]
    fn root_and_brackets_emit_stretchable_painter_primitives() {
        let measure = MockFixedTextMeasure;
        let ast = parse_math_source("(\\sqrt{x+1})", true);
        let layout = layout_expr(&ast, 20.0, &measure);

        assert!(layout
            .primitives
            .iter()
            .any(|p| matches!(p, DrawPrimitive::RadicalSign { .. })));
        assert_eq!(
            layout
                .primitives
                .iter()
                .filter(|p| matches!(p, DrawPrimitive::StretchableBracket { .. }))
                .count(),
            2
        );
    }

    #[test]
    fn integral_layout_emits_stretchable_integral_primitive() {
        let measure = MockFixedTextMeasure;
        let ast = parse_math_source("\\int_{0}^{1} x", true);
        let layout = layout_expr(&ast, 20.0, &measure);

        assert!(layout
            .primitives
            .iter()
            .any(|p| matches!(p, DrawPrimitive::IntegralSign { .. })));
    }
}
