use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotFunctionSlot {
    pub expr: String,
    pub color: [u8; 3],
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotterItem {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub functions: [PlotFunctionSlot; 3],
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub x_log: bool,
    pub y_log: bool,
    pub show_analysis: bool,
}

impl PlotterItem {
    pub fn new_default(id: u64, x: f32, y: f32) -> Self {
        Self {
            id,
            x,
            y,
            width: 380.0,
            height: 250.0,
            functions: [
                PlotFunctionSlot {
                    expr: String::from("sin(x)"),
                    color: [17, 24, 39],
                    visible: true,
                },
                PlotFunctionSlot {
                    expr: String::new(),
                    color: [22, 163, 74],
                    visible: true,
                },
                PlotFunctionSlot {
                    expr: String::new(),
                    color: [220, 38, 38],
                    visible: true,
                },
            ],
            x_min: -10.0,
            x_max: 10.0,
            y_min: -2.0,
            y_max: 2.0,
            x_log: false,
            y_log: false,
            show_analysis: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisPoint {
    pub plot_x: f64,
    pub plot_y: f64,
    pub data_x: f64,
    pub data_y: f64,
    pub label: String,
    pub color: [u8; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct SampledCurve {
    pub slot_index: usize,
    pub color: [u8; 3],
    pub segments: Vec<Vec<[f64; 2]>>,
    pub integral: Option<f64>,
    pub extrema: Vec<AnalysisPoint>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlotSampleResult {
    pub curves: Vec<SampledCurve>,
    pub intersections: Vec<AnalysisPoint>,
}

pub fn extract_plottable_rhs(source: &str) -> String {
    let rhs = source.split('=').next_back().unwrap_or(source).trim();
    normalize_math_syntax(rhs)
}

pub fn normalize_math_syntax(raw: &str) -> String {
    let mut s = raw
        .replace("\\left", "")
        .replace("\\right", "")
        .replace("\\cdot", "*")
        .replace("\\times", "*")
        .replace(['·', '×'], "*")
        .replace("\\pi", "pi")
        .replace('π', "pi")
        .replace("\\ln", "ln")
        .replace("\\log", "log")
        .replace("\\sin", "sin")
        .replace("\\cos", "cos")
        .replace("\\tan", "tan")
        .replace("\\asin", "asin")
        .replace("\\acos", "acos")
        .replace("\\atan", "atan")
        .replace("\\sinh", "sinh")
        .replace("\\cosh", "cosh")
        .replace("\\tanh", "tanh")
        .replace("\\exp", "exp")
        .replace("\\abs", "abs")
        .replace("\\sqrt", "sqrt");

    // Expand \frac{a}{b} iteratively
    for _ in 0..5 {
        if let Some(pos) = s.find("\\frac") {
            let rest = &s[pos + 5..];
            if let Some((num, after_num)) = extract_braced(rest) {
                if let Some((den, after_den)) = extract_braced(after_num) {
                    let prefix = &s[..pos];
                    s = format!("{prefix}(({num})/({den})){after_den}");
                    continue;
                }
            }
        }
        break;
    }

    s.replace('{', "(").replace('}', ")")
}

fn extract_braced(input: &str) -> Option<(&str, &str)> {
    let trimmed = input.trim_start();
    let rest = trimmed.strip_prefix('{')?;
    let mut depth = 1_usize;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&rest[..idx], &rest[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

pub fn eval_expr(expr: &str, x: f64) -> Option<f64> {
    let normalized = normalize_math_syntax(expr);
    let tokens = tokenize(&normalized)?;
    let mut parser = ExprParser { tokens: &tokens, pos: 0, x };
    let val = parser.parse_additive()?;
    if parser.pos == parser.tokens.len() && val.is_finite() {
        Some(val)
    } else {
        None
    }
}

pub fn sample_plotter(plotter: &PlotterItem, steps: usize) -> PlotSampleResult {
    let steps = steps.max(20);
    let mut curves = Vec::new();
    let mut valid_slots: Vec<(usize, String, [u8; 3])> = Vec::new();

    let (x_lo, x_hi) = if plotter.x_log {
        let min_pos = plotter.x_min.max(1e-4);
        let max_pos = plotter.x_max.max(min_pos * 10.0);
        (min_pos.log10(), max_pos.log10())
    } else {
        (plotter.x_min, plotter.x_max)
    };

    let y_span = (plotter.y_max - plotter.y_min).abs().max(1e-6);

    for (slot_idx, slot) in plotter.functions.iter().enumerate() {
        let trimmed = slot.expr.trim();
        if !slot.visible || trimmed.is_empty() {
            continue;
        }
        let expr_str = extract_plottable_rhs(trimmed);
        valid_slots.push((slot_idx, expr_str.clone(), slot.color));

        let mut raw_samples: Vec<(f64, Option<f64>)> = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let sample_coord = x_lo + t * (x_hi - x_lo);
            let data_x = if plotter.x_log {
                10.0_f64.powf(sample_coord)
            } else {
                sample_coord
            };
            let data_y = eval_expr(&expr_str, data_x);
            raw_samples.push((data_x, data_y));
        }

        // Definite integral in real data coordinates
        let mut integral_acc = 0.0_f64;
        let mut integral_pairs = 0_usize;
        for w in raw_samples.windows(2) {
            if let (Some(y0), Some(y1)) = (w[0].1, w[1].1) {
                integral_acc += 0.5 * (y0 + y1) * (w[1].0 - w[0].0);
                integral_pairs += 1;
            }
        }

        // Build plot segments (applying manual log10 transform when x_log / y_log is active)
        let mut segments = Vec::new();
        let mut current = Vec::new();
        let mut prev_plot_y: Option<f64> = None;

        for &(dx, dy_opt) in &raw_samples {
            let mapped = dy_opt.and_then(|dy| {
                let px = if plotter.x_log {
                    if dx > 0.0 {
                        dx.log10()
                    } else {
                        return None;
                    }
                } else {
                    dx
                };
                let py = if plotter.y_log {
                    if dy > 0.0 {
                        dy.log10()
                    } else {
                        return None;
                    }
                } else {
                    dy
                };
                if px.is_finite() && py.is_finite() && py.abs() < 1e9 {
                    Some((px, py))
                } else {
                    None
                }
            });

            match mapped {
                Some((px, py)) => {
                    let jump = prev_plot_y.is_some_and(|py_prev| {
                        !plotter.y_log && (py - py_prev).abs() > y_span * 4.0
                    });
                    if jump {
                        if current.len() > 1 {
                            segments.push(current);
                        }
                        current = vec![[px, py]];
                    } else {
                        current.push([px, py]);
                    }
                    prev_plot_y = Some(py);
                }
                None => {
                    if current.len() > 1 {
                        segments.push(current);
                    }
                    current = Vec::new();
                    prev_plot_y = None;
                }
            }
        }
        if current.len() > 1 {
            segments.push(current);
        }

        // Extrema detection
        let mut extrema = Vec::new();
        for w in raw_samples.windows(3) {
            if let ((_, Some(y0)), (x1, Some(y1)), (_, Some(y2))) = (w[0], w[1], w[2]) {
                if (y1 < y0 && y1 <= y2) || (y1 > y0 && y1 >= y2) {
                    let plot_x = if plotter.x_log { x1.log10() } else { x1 };
                    let plot_y = if plotter.y_log {
                        if y1 > 0.0 {
                            y1.log10()
                        } else {
                            continue;
                        }
                    } else {
                        y1
                    };
                    extrema.push(AnalysisPoint {
                        plot_x,
                        plot_y,
                        data_x: x1,
                        data_y: y1,
                        label: format!("({x1:.2}, {y1:.2})"),
                        color: [220, 38, 38],
                    });
                }
                if extrema.len() >= 6 {
                    break;
                }
            }
        }

        curves.push(SampledCurve {
            slot_index: slot_idx,
            color: slot.color,
            segments,
            integral: (integral_pairs > 5).then_some(integral_acc),
            extrema,
        });
    }

    // Intersections between active functions
    let mut intersections = Vec::new();
    for i in 0..valid_slots.len() {
        for j in (i + 1)..valid_slots.len() {
            let f1 = &valid_slots[i].1;
            let f2 = &valid_slots[j].1;
            let mut prev_x = if plotter.x_log { 10.0_f64.powf(x_lo) } else { x_lo };
            let mut prev_d = eval_expr(f1, prev_x).zip(eval_expr(f2, prev_x)).map(|(a, b)| a - b);

            for k in 1..=200 {
                let t = k as f64 / 200.0;
                let coord = x_lo + t * (x_hi - x_lo);
                let cx = if plotter.x_log { 10.0_f64.powf(coord) } else { coord };
                let cur_d = eval_expr(f1, cx).zip(eval_expr(f2, cx)).map(|(a, b)| a - b);
                if let (Some(d0), Some(d1)) = (prev_d, cur_d) {
                    if d0 * d1 <= 0.0 && (d1 - d0).abs() < y_span * 2.0 {
                        let frac = d0.abs() / (d0.abs() + d1.abs() + 1e-12);
                        let ix = prev_x + frac * (cx - prev_x);
                        if let Some(iy) = eval_expr(f1, ix) {
                            let plot_x = if plotter.x_log { ix.log10() } else { ix };
                            let plot_y = if plotter.y_log {
                                if iy > 0.0 {
                                    iy.log10()
                                } else {
                                    prev_x = cx;
                                    prev_d = cur_d;
                                    continue;
                                }
                            } else {
                                iy
                            };
                            intersections.push(AnalysisPoint {
                                plot_x,
                                plot_y,
                                data_x: ix,
                                data_y: iy,
                                label: format!("({:.2}, {:.2})", ix, iy),
                                color: [124, 58, 237],
                            });
                            if intersections.len() >= 6 {
                                break;
                            }
                        }
                    }
                }
                prev_x = cx;
                prev_d = cur_d;
            }
        }
    }

    PlotSampleResult {
        curves,
        intersections,
    }
}

pub fn auto_y_bounds(functions: &[PlotFunctionSlot], x_min: f64, x_max: f64) -> (f64, f64) {
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for slot in functions {
        let trimmed = slot.expr.trim();
        if !slot.visible || trimmed.is_empty() {
            continue;
        }
        let expr = extract_plottable_rhs(trimmed);
        for i in 0..=160 {
            let x = x_min + (i as f64 / 160.0) * (x_max - x_min);
            if let Some(y) = eval_expr(&expr, x) {
                if y.abs() < 1e7 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
    }

    if !min_y.is_finite() || !max_y.is_finite() {
        return (-10.0, 10.0);
    }
    if (max_y - min_y).abs() < 1e-6 {
        return (min_y - 5.0, max_y + 5.0);
    }
    let pad = (max_y - min_y) * 0.12;
    (min_y - pad, max_y + pad)
}

pub fn format_axis_tick(plot_value: f64, is_log: bool) -> String {
    let real_val = if is_log { 10.0_f64.powf(plot_value) } else { plot_value };
    if !real_val.is_finite() {
        return String::new();
    }
    if real_val.abs() < 1e-9 {
        return String::from("0");
    }
    let abs = real_val.abs();
    if abs >= 10_000.0 || (is_log && abs < 0.01) {
        return format!("{real_val:.1e}");
    }
    if abs >= 1000.0 {
        let k = real_val / 1000.0;
        let s = format!("{k:.1}");
        return format!("{}k", s.trim_end_matches(".0"));
    }
    if (real_val - real_val.round()).abs() < 1e-6 {
        return format!("{:.0}", real_val.round());
    }
    format!("{real_val:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Option<Vec<Tok>> {
    let mut raw = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                let c = bytes[i] as char;
                if c.is_ascii_digit() || c == '.' {
                    i += 1;
                } else {
                    break;
                }
            }
            let num = input[start..i].parse::<f64>().ok()?;
            raw.push(Tok::Num(num));
            continue;
        }
        if ch.is_ascii_alphabetic() {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i] as char).is_ascii_alphanumeric() {
                i += 1;
            }
            raw.push(Tok::Ident(input[start..i].to_string()));
            continue;
        }
        let tok = match ch {
            '+' => Tok::Plus,
            '-' => Tok::Minus,
            '*' => Tok::Star,
            '/' => Tok::Slash,
            '^' => Tok::Caret,
            '(' => Tok::LParen,
            ')' => Tok::RParen,
            _ => return None,
        };
        raw.push(tok);
        i += 1;
    }

    // Insert implicit multiplication tokens (e.g., 2x -> 2*x, (x)(x+1) -> (x)*(x+1))
    let mut out = Vec::with_capacity(raw.len() * 2);
    for tok in raw {
        if let Some(prev) = out.last() {
            let prev_is_val = matches!(prev, Tok::Num(_) | Tok::RParen)
                || matches!(prev, Tok::Ident(name) if !is_func_name(name));
            let next_starts_val = matches!(tok, Tok::Num(_) | Tok::Ident(_) | Tok::LParen);
            if prev_is_val && next_starts_val {
                out.push(Tok::Star);
            }
        }
        out.push(tok);
    }
    Some(out)
}

fn is_func_name(name: &str) -> bool {
    matches!(
        name,
        "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "sinh"
            | "cosh"
            | "tanh"
            | "sqrt"
            | "ln"
            | "log"
            | "exp"
            | "abs"
    )
}

struct ExprParser<'a> {
    tokens: &'a [Tok],
    pos: usize,
    x: f64,
}

impl ExprParser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn parse_additive(&mut self) -> Option<f64> {
        let mut lhs = self.parse_multiplicative()?;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::Plus => {
                    self.pos += 1;
                    lhs += self.parse_multiplicative()?;
                }
                Tok::Minus => {
                    self.pos += 1;
                    lhs -= self.parse_multiplicative()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_multiplicative(&mut self) -> Option<f64> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::Star => {
                    self.pos += 1;
                    lhs *= self.parse_unary()?;
                }
                Tok::Slash => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    lhs /= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Tok::Minus) => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            Some(Tok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_primary()?;
        if matches!(self.peek(), Some(Tok::Caret)) {
            self.pos += 1;
            let exp = self.parse_unary()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        let tok = self.peek()?.clone();
        self.pos += 1;
        match tok {
            Tok::Num(n) => Some(n),
            Tok::LParen => {
                let v = self.parse_additive()?;
                if !matches!(self.peek(), Some(Tok::RParen)) {
                    return None;
                }
                self.pos += 1;
                Some(v)
            }
            Tok::Ident(name) => {
                if matches!(self.peek(), Some(Tok::LParen)) && is_func_name(&name) {
                    self.pos += 1;
                    let arg = self.parse_additive()?;
                    if !matches!(self.peek(), Some(Tok::RParen)) {
                        return None;
                    }
                    self.pos += 1;
                    return match name.as_str() {
                        "sin" => Some(arg.sin()),
                        "cos" => Some(arg.cos()),
                        "tan" => Some(arg.tan()),
                        "asin" => Some(arg.asin()),
                        "acos" => Some(arg.acos()),
                        "atan" => Some(arg.atan()),
                        "sinh" => Some(arg.sinh()),
                        "cosh" => Some(arg.cosh()),
                        "tanh" => Some(arg.tanh()),
                        "sqrt" => Some(arg.sqrt()),
                        "ln" => Some(arg.ln()),
                        "log" => Some(arg.log10()),
                        "exp" => Some(arg.exp()),
                        "abs" => Some(arg.abs()),
                        _ => None,
                    };
                }
                match name.as_str() {
                    "pi" => Some(std::f64::consts::PI),
                    "e" => Some(std::f64::consts::E),
                    _ => Some(self.x),
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_expressions_with_implicit_multiplication_and_functions() {
        let val = eval_expr("2x^2 + 3x - 1", 4.0).unwrap();
        assert!((val - 43.0).abs() < 1e-9);

        let trig = eval_expr("sin(pi/2) + sqrt(16)", 0.0).unwrap();
        assert!((trig - 5.0).abs() < 1e-9);
    }

    #[test]
    fn computes_definite_integral_and_extrema() {
        let mut plotter = PlotterItem::new_default(1, 0.0, 0.0);
        plotter.functions[0].expr = String::from("x^2");
        plotter.x_min = -3.0;
        plotter.x_max = 3.0;
        plotter.y_min = -1.0;
        plotter.y_max = 10.0;

        let sampled = sample_plotter(&plotter, 300);
        assert_eq!(sampled.curves.len(), 1);
        let integral = sampled.curves[0].integral.unwrap();
        // Integral of x^2 from -3 to 3 is 18.0
        assert!((integral - 18.0).abs() < 0.05);
        assert!(!sampled.curves[0].extrema.is_empty());
    }

    #[test]
    fn log10_axis_transforms_points_and_formats_ticks() {
        let mut plotter = PlotterItem::new_default(2, 0.0, 0.0);
        plotter.functions[0].expr = String::from("x");
        plotter.x_min = 1.0;
        plotter.x_max = 100.0;
        plotter.y_min = 1.0;
        plotter.y_max = 100.0;
        plotter.x_log = true;
        plotter.y_log = true;

        let sampled = sample_plotter(&plotter, 100);
        let first_pt = sampled.curves[0].segments[0][0];
        let last_pt = *sampled.curves[0].segments[0].last().unwrap();
        assert!((first_pt[0] - 0.0).abs() < 1e-6);
        assert!((last_pt[0] - 2.0).abs() < 1e-6);
        assert_eq!(format_axis_tick(2.0, true), "100");
        assert_eq!(format_axis_tick(1500.0, false), "1.5k");
    }
}
