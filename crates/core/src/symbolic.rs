use crate::plotter::{eval_expr, normalize_math_syntax};

#[derive(Debug, Clone, PartialEq)]
pub struct SymbolicProposal {
    pub description: String,
    pub result_source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SymExpr {
    Const(f64),
    Var(String),
    Neg(Box<SymExpr>),
    Add(Box<SymExpr>, Box<SymExpr>),
    Sub(Box<SymExpr>, Box<SymExpr>),
    Mul(Box<SymExpr>, Box<SymExpr>),
    Div(Box<SymExpr>, Box<SymExpr>),
    Pow(Box<SymExpr>, Box<SymExpr>),
    Func(String, Box<SymExpr>),
}

pub fn propose_symbolic_actions(source: &str) -> Vec<SymbolicProposal> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut proposals = Vec::new();
    let eq_parts: Vec<&str> = trimmed.split('=').collect();

    if eq_parts.len() == 2 {
        let lhs_raw = eq_parts[0].trim();
        let rhs_raw = eq_parts[1].trim();
        let lhs_norm = normalize_math_syntax(lhs_raw);
        let rhs_norm = normalize_math_syntax(rhs_raw);

        if let Some(rhs_ast) = parse_sym(&rhs_norm) {
            let simp = simplify(&rhs_ast);
            let simp_str = format_sym(&simp);
            if simp_str != rhs_norm {
                proposals.push(SymbolicProposal {
                    description: String::from("Simplify right-hand side"),
                    result_source: format!("{lhs_raw} = {simp_str}"),
                });
            }
        }

        let mut vars = Vec::new();
        if let Some(l) = parse_sym(&lhs_norm) {
            collect_vars(&l, &mut vars);
        }
        if let Some(r) = parse_sym(&rhs_norm) {
            collect_vars(&r, &mut vars);
        }
        for var in vars.into_iter().take(2) {
            if let Some(solution) = solve_linear_or_quadratic(&lhs_norm, &rhs_norm, &var) {
                proposals.push(SymbolicProposal {
                    description: format!("Solve for {var}"),
                    result_source: solution,
                });
            }
        }
        return proposals;
    }

    let norm = normalize_math_syntax(trimmed);
    let Some(ast) = parse_sym(&norm) else {
        return proposals;
    };

    let simp = simplify(&ast);
    let simp_str = format_sym(&simp);
    if simp_str != norm {
        proposals.push(SymbolicProposal {
            description: String::from("Simplify expression"),
            result_source: format!("{trimmed} = {simp_str}"),
        });
    }

    let mut vars = Vec::new();
    collect_vars(&ast, &mut vars);
    if let Some(var) = vars.first() {
        let deriv = simplify(&derivative(&ast, var));
        let deriv_str = format_sym(&deriv);
        proposals.push(SymbolicProposal {
            description: format!("Derivative d/d{var}"),
            result_source: format!("\\frac{{d}}{{d{var}}}({trimmed}) = {deriv_str}"),
        });
    }

    proposals
}

pub fn simplify(expr: &SymExpr) -> SymExpr {
    match expr {
        SymExpr::Const(c) => SymExpr::Const(clean_zero(*c)),
        SymExpr::Var(v) => SymExpr::Var(v.clone()),
        SymExpr::Neg(inner) => match simplify(inner) {
            SymExpr::Const(c) => SymExpr::Const(clean_zero(-c)),
            SymExpr::Neg(x) => *x,
            other => SymExpr::Neg(Box::new(other)),
        },
        SymExpr::Add(a, b) => {
            let sa = simplify(a);
            let sb = simplify(b);
            match (&sa, &sb) {
                (SymExpr::Const(x), SymExpr::Const(y)) => SymExpr::Const(clean_zero(x + y)),
                (SymExpr::Const(x), _) if is_zero(*x) => sb,
                (_, SymExpr::Const(y)) if is_zero(*y) => sa,
                (SymExpr::Var(v1), SymExpr::Var(v2)) if v1 == v2 => {
                    SymExpr::Mul(Box::new(SymExpr::Const(2.0)), Box::new(SymExpr::Var(v1.clone())))
                }
                (SymExpr::Mul(c1, v1), SymExpr::Var(v2))
                    if matches!(&**c1, SymExpr::Const(_))
                        && matches!(&**v1, SymExpr::Var(name) if name == v2) =>
                {
                    if let SymExpr::Const(k) = **c1 {
                        SymExpr::Mul(
                            Box::new(SymExpr::Const(k + 1.0)),
                            Box::new(SymExpr::Var(v2.clone())),
                        )
                    } else {
                        unreachable!()
                    }
                }
                (SymExpr::Mul(c1, v1), SymExpr::Mul(c2, v2))
                    if matches!(&**c1, SymExpr::Const(_))
                        && matches!(&**c2, SymExpr::Const(_))
                        && v1 == v2 =>
                {
                    if let (SymExpr::Const(k1), SymExpr::Const(k2)) = (&**c1, &**c2) {
                        simplify(&SymExpr::Mul(
                            Box::new(SymExpr::Const(k1 + k2)),
                            v1.clone(),
                        ))
                    } else {
                        unreachable!()
                    }
                }
                _ => SymExpr::Add(Box::new(sa), Box::new(sb)),
            }
        }
        SymExpr::Sub(a, b) => {
            let sa = simplify(a);
            let sb = simplify(b);
            match (&sa, &sb) {
                (SymExpr::Const(x), SymExpr::Const(y)) => SymExpr::Const(clean_zero(x - y)),
                (_, SymExpr::Const(y)) if is_zero(*y) => sa,
                (SymExpr::Const(x), _) if is_zero(*x) => simplify(&SymExpr::Neg(Box::new(sb))),
                _ if sa == sb => SymExpr::Const(0.0),
                _ => SymExpr::Sub(Box::new(sa), Box::new(sb)),
            }
        }
        SymExpr::Mul(a, b) => {
            let sa = simplify(a);
            let sb = simplify(b);
            match (&sa, &sb) {
                (SymExpr::Const(x), SymExpr::Const(y)) => SymExpr::Const(clean_zero(x * y)),
                (SymExpr::Const(x), _) | (_, SymExpr::Const(x)) if is_zero(*x) => {
                    SymExpr::Const(0.0)
                }
                (SymExpr::Const(x), _) if is_one(*x) => sb,
                (_, SymExpr::Const(y)) if is_one(*y) => sa,
                (SymExpr::Const(x), SymExpr::Mul(c, inner))
                    if matches!(&**c, SymExpr::Const(_)) =>
                {
                    if let SymExpr::Const(k) = **c {
                        simplify(&SymExpr::Mul(
                            Box::new(SymExpr::Const(x * k)),
                            inner.clone(),
                        ))
                    } else {
                        unreachable!()
                    }
                }
                _ => SymExpr::Mul(Box::new(sa), Box::new(sb)),
            }
        }
        SymExpr::Div(a, b) => {
            let sa = simplify(a);
            let sb = simplify(b);
            match (&sa, &sb) {
                (SymExpr::Const(x), _) if is_zero(*x) => SymExpr::Const(0.0),
                (_, SymExpr::Const(y)) if is_one(*y) => sa,
                (SymExpr::Const(x), SymExpr::Const(y)) if !is_zero(*y) => {
                    SymExpr::Const(clean_zero(x / y))
                }
                _ => SymExpr::Div(Box::new(sa), Box::new(sb)),
            }
        }
        SymExpr::Pow(base, exp) => {
            let sb = simplify(base);
            let se = simplify(exp);
            match (&sb, &se) {
                (_, SymExpr::Const(e)) if is_zero(*e) => SymExpr::Const(1.0),
                (_, SymExpr::Const(e)) if is_one(*e) => sb,
                (SymExpr::Const(b), SymExpr::Const(e)) => SymExpr::Const(clean_zero(b.powf(*e))),
                _ => SymExpr::Pow(Box::new(sb), Box::new(se)),
            }
        }
        SymExpr::Func(name, arg) => {
            let sarg = simplify(arg);
            if let SymExpr::Const(v) = sarg {
                let eval = match name.as_str() {
                    "sin" => Some(v.sin()),
                    "cos" => Some(v.cos()),
                    "tan" => Some(v.tan()),
                    "sqrt" if v >= 0.0 => Some(v.sqrt()),
                    "ln" if v > 0.0 => Some(v.ln()),
                    "exp" => Some(v.exp()),
                    _ => None,
                };
                if let Some(res) = eval.filter(|n| n.is_finite()) {
                    return SymExpr::Const(clean_zero(res));
                }
            }
            SymExpr::Func(name.clone(), Box::new(sarg))
        }
    }
}

pub fn derivative(expr: &SymExpr, var: &str) -> SymExpr {
    match expr {
        SymExpr::Const(_) => SymExpr::Const(0.0),
        SymExpr::Var(v) => SymExpr::Const(if v == var { 1.0 } else { 0.0 }),
        SymExpr::Neg(a) => SymExpr::Neg(Box::new(derivative(a, var))),
        SymExpr::Add(a, b) => SymExpr::Add(
            Box::new(derivative(a, var)),
            Box::new(derivative(b, var)),
        ),
        SymExpr::Sub(a, b) => SymExpr::Sub(
            Box::new(derivative(a, var)),
            Box::new(derivative(b, var)),
        ),
        SymExpr::Mul(a, b) => SymExpr::Add(
            Box::new(SymExpr::Mul(Box::new(derivative(a, var)), b.clone())),
            Box::new(SymExpr::Mul(a.clone(), Box::new(derivative(b, var)))),
        ),
        SymExpr::Div(a, b) => SymExpr::Div(
            Box::new(SymExpr::Sub(
                Box::new(SymExpr::Mul(Box::new(derivative(a, var)), b.clone())),
                Box::new(SymExpr::Mul(a.clone(), Box::new(derivative(b, var)))),
            )),
            Box::new(SymExpr::Pow(b.clone(), Box::new(SymExpr::Const(2.0)))),
        ),
        SymExpr::Pow(base, exp) => {
            if let SymExpr::Const(n) = **exp {
                let power_term = SymExpr::Mul(
                    Box::new(SymExpr::Const(n)),
                    Box::new(SymExpr::Pow(
                        base.clone(),
                        Box::new(SymExpr::Const(n - 1.0)),
                    )),
                );
                SymExpr::Mul(Box::new(power_term), Box::new(derivative(base, var)))
            } else {
                // Fallback for f(x)^g(x) when exponent depends on var: f^g * (g'*ln(f) + g*f'/f)
                let term1 = SymExpr::Mul(
                    Box::new(derivative(exp, var)),
                    Box::new(SymExpr::Func(String::from("ln"), base.clone())),
                );
                let term2 = SymExpr::Div(
                    Box::new(SymExpr::Mul(exp.clone(), Box::new(derivative(base, var)))),
                    base.clone(),
                );
                SymExpr::Mul(
                    Box::new(expr.clone()),
                    Box::new(SymExpr::Add(Box::new(term1), Box::new(term2))),
                )
            }
        }
        SymExpr::Func(name, arg) => {
            let da = derivative(arg, var);
            let outer = match name.as_str() {
                "sin" => SymExpr::Func(String::from("cos"), arg.clone()),
                "cos" => SymExpr::Neg(Box::new(SymExpr::Func(String::from("sin"), arg.clone()))),
                "tan" => SymExpr::Div(
                    Box::new(SymExpr::Const(1.0)),
                    Box::new(SymExpr::Pow(
                        Box::new(SymExpr::Func(String::from("cos"), arg.clone())),
                        Box::new(SymExpr::Const(2.0)),
                    )),
                ),
                "ln" => SymExpr::Div(Box::new(SymExpr::Const(1.0)), arg.clone()),
                "exp" => SymExpr::Func(String::from("exp"), arg.clone()),
                "sqrt" => SymExpr::Div(
                    Box::new(SymExpr::Const(1.0)),
                    Box::new(SymExpr::Mul(
                        Box::new(SymExpr::Const(2.0)),
                        Box::new(SymExpr::Func(String::from("sqrt"), arg.clone())),
                    )),
                ),
                _ => SymExpr::Const(0.0),
            };
            SymExpr::Mul(Box::new(outer), Box::new(da))
        }
    }
}

pub fn solve_linear_or_quadratic(lhs: &str, rhs: &str, var: &str) -> Option<String> {
    let diff = format!("({lhs}) - ({rhs})");
    let ast = parse_sym(&diff)?;
    let mut vars = Vec::new();
    collect_vars(&ast, &mut vars);
    if vars.iter().any(|v| v != var) {
        return None;
    }

    // Substitute var -> x for eval_expr
    let replaced = replace_var_with_x(&ast, var);
    let expr_x = format_sym(&replaced);

    let y0 = eval_expr(&expr_x, 0.0)?;
    let y1 = eval_expr(&expr_x, 1.0)?;
    let y_neg1 = eval_expr(&expr_x, -1.0)?;
    let y2 = eval_expr(&expr_x, 2.0)?;
    let y3 = eval_expr(&expr_x, 3.0)?;

    let c = y0;
    let a = (y1 + y_neg1 - 2.0 * y0) * 0.5;
    let b = (y1 - y_neg1) * 0.5;

    let check2 = a * 4.0 + b * 2.0 + c;
    let check3 = a * 9.0 + b * 3.0 + c;
    if (check2 - y2).abs() > 1e-6 || (check3 - y3).abs() > 1e-6 {
        return None;
    }

    if a.abs() < 1e-9 {
        if b.abs() < 1e-9 {
            return None;
        }
        let root = clean_zero(-c / b);
        return Some(format!("{var} = {}", format_num(root)));
    }

    let disc = b * b - 4.0 * a * c;
    if disc < -1e-9 {
        return None;
    }
    if disc.abs() <= 1e-9 {
        let root = clean_zero(-b / (2.0 * a));
        return Some(format!("{var} = {}", format_num(root)));
    }
    let sqrt_d = disc.sqrt();
    let r1 = clean_zero((-b - sqrt_d) / (2.0 * a));
    let r2 = clean_zero((-b + sqrt_d) / (2.0 * a));
    let (low, high) = if r1 <= r2 { (r1, r2) } else { (r2, r1) };
    Some(format!(
        "{var}_1 = {}, {var}_2 = {}",
        format_num(low),
        format_num(high)
    ))
}

fn replace_var_with_x(expr: &SymExpr, target: &str) -> SymExpr {
    match expr {
        SymExpr::Const(c) => SymExpr::Const(*c),
        SymExpr::Var(v) => SymExpr::Var(if v == target {
            String::from("x")
        } else {
            v.clone()
        }),
        SymExpr::Neg(a) => SymExpr::Neg(Box::new(replace_var_with_x(a, target))),
        SymExpr::Add(a, b) => SymExpr::Add(
            Box::new(replace_var_with_x(a, target)),
            Box::new(replace_var_with_x(b, target)),
        ),
        SymExpr::Sub(a, b) => SymExpr::Sub(
            Box::new(replace_var_with_x(a, target)),
            Box::new(replace_var_with_x(b, target)),
        ),
        SymExpr::Mul(a, b) => SymExpr::Mul(
            Box::new(replace_var_with_x(a, target)),
            Box::new(replace_var_with_x(b, target)),
        ),
        SymExpr::Div(a, b) => SymExpr::Div(
            Box::new(replace_var_with_x(a, target)),
            Box::new(replace_var_with_x(b, target)),
        ),
        SymExpr::Pow(a, b) => SymExpr::Pow(
            Box::new(replace_var_with_x(a, target)),
            Box::new(replace_var_with_x(b, target)),
        ),
        SymExpr::Func(name, a) => {
            SymExpr::Func(name.clone(), Box::new(replace_var_with_x(a, target)))
        }
    }
}

pub fn format_sym(expr: &SymExpr) -> String {
    match expr {
        SymExpr::Const(c) => format_num(*c),
        SymExpr::Var(v) => v.clone(),
        SymExpr::Neg(a) => format!("-{}", wrap_if_needed(a, 3)),
        SymExpr::Add(a, b) => format!("{} + {}", format_sym(a), format_sym(b)),
        SymExpr::Sub(a, b) => format!("{} - {}", format_sym(a), wrap_if_needed(b, 2)),
        SymExpr::Mul(a, b) => match (&**a, &**b) {
            (SymExpr::Const(c), SymExpr::Var(v)) => format!("{}{v}", format_num(*c)),
            (SymExpr::Const(c), SymExpr::Pow(_, _)) => {
                format!("{}{}", format_num(*c), format_sym(b))
            }
            _ => format!("{}*{}", wrap_if_needed(a, 2), wrap_if_needed(b, 2)),
        },
        SymExpr::Div(a, b) => format!("{}/{}", wrap_if_needed(a, 3), wrap_if_needed(b, 3)),
        SymExpr::Pow(a, b) => format!("{}^{}", wrap_if_needed(a, 4), wrap_if_needed(b, 4)),
        SymExpr::Func(name, a) => format!("{name}({})", format_sym(a)),
    }
}

fn wrap_if_needed(expr: &SymExpr, min_prec: u8) -> String {
    let prec = match expr {
        SymExpr::Add(_, _) | SymExpr::Sub(_, _) => 1,
        SymExpr::Mul(_, _) | SymExpr::Div(_, _) => 2,
        SymExpr::Neg(_) => 3,
        SymExpr::Pow(_, _) => 4,
        SymExpr::Const(_) | SymExpr::Var(_) | SymExpr::Func(_, _) => 5,
    };
    if prec < min_prec {
        format!("({})", format_sym(expr))
    } else {
        format_sym(expr)
    }
}

fn collect_vars(expr: &SymExpr, out: &mut Vec<String>) {
    match expr {
        SymExpr::Const(_) => {}
        SymExpr::Var(v) => {
            if v != "pi" && v != "e" && !out.contains(v) {
                out.push(v.clone());
            }
        }
        SymExpr::Neg(a) | SymExpr::Func(_, a) => collect_vars(a, out),
        SymExpr::Add(a, b)
        | SymExpr::Sub(a, b)
        | SymExpr::Mul(a, b)
        | SymExpr::Div(a, b)
        | SymExpr::Pow(a, b) => {
            collect_vars(a, out);
            collect_vars(b, out);
        }
    }
}

fn clean_zero(v: f64) -> f64 {
    if v.abs() < 1e-12 { 0.0 } else { v }
}

fn is_zero(v: f64) -> bool {
    v.abs() < 1e-12
}

fn is_one(v: f64) -> bool {
    (v - 1.0).abs() < 1e-12
}

fn format_num(v: f64) -> String {
    let v = clean_zero(v);
    if (v - v.round()).abs() < 1e-9 {
        format!("{:.0}", v.round())
    } else {
        format!("{v:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum SymTok {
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

pub fn parse_sym(input: &str) -> Option<SymExpr> {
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
            while i < bytes.len() && ((bytes[i] as char).is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            raw.push(SymTok::Num(input[start..i].parse::<f64>().ok()?));
            continue;
        }
        if ch.is_ascii_alphabetic() {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i] as char).is_ascii_alphanumeric() {
                i += 1;
            }
            raw.push(SymTok::Ident(input[start..i].to_string()));
            continue;
        }
        let tok = match ch {
            '+' => SymTok::Plus,
            '-' => SymTok::Minus,
            '*' => SymTok::Star,
            '/' => SymTok::Slash,
            '^' => SymTok::Caret,
            '(' => SymTok::LParen,
            ')' => SymTok::RParen,
            _ => return None,
        };
        raw.push(tok);
        i += 1;
    }

    let mut tokens = Vec::with_capacity(raw.len() * 2);
    for tok in raw {
        if let Some(prev) = tokens.last() {
            let prev_is_val = matches!(prev, SymTok::Num(_) | SymTok::RParen)
                || matches!(prev, SymTok::Ident(name) if !is_sym_func(name));
            let next_starts_val = matches!(tok, SymTok::Num(_) | SymTok::Ident(_) | SymTok::LParen);
            if prev_is_val && next_starts_val {
                tokens.push(SymTok::Star);
            }
        }
        tokens.push(tok);
    }

    let mut parser = SymParser { tokens: &tokens, pos: 0 };
    let expr = parser.parse_add()?;
    if parser.pos == parser.tokens.len() {
        Some(expr)
    } else {
        None
    }
}

fn is_sym_func(name: &str) -> bool {
    matches!(name, "sin" | "cos" | "tan" | "sqrt" | "ln" | "exp")
}

struct SymParser<'a> {
    tokens: &'a [SymTok],
    pos: usize,
}

impl SymParser<'_> {
    fn peek(&self) -> Option<&SymTok> {
        self.tokens.get(self.pos)
    }

    fn parse_add(&mut self) -> Option<SymExpr> {
        let mut lhs = self.parse_mul()?;
        while let Some(tok) = self.peek() {
            match tok {
                SymTok::Plus => {
                    self.pos += 1;
                    lhs = SymExpr::Add(Box::new(lhs), Box::new(self.parse_mul()?));
                }
                SymTok::Minus => {
                    self.pos += 1;
                    lhs = SymExpr::Sub(Box::new(lhs), Box::new(self.parse_mul()?));
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_mul(&mut self) -> Option<SymExpr> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            match tok {
                SymTok::Star => {
                    self.pos += 1;
                    lhs = SymExpr::Mul(Box::new(lhs), Box::new(self.parse_unary()?));
                }
                SymTok::Slash => {
                    self.pos += 1;
                    lhs = SymExpr::Div(Box::new(lhs), Box::new(self.parse_unary()?));
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<SymExpr> {
        match self.peek() {
            Some(SymTok::Minus) => {
                self.pos += 1;
                Some(SymExpr::Neg(Box::new(self.parse_unary()?)))
            }
            Some(SymTok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            _ => self.parse_pow(),
        }
    }

    fn parse_pow(&mut self) -> Option<SymExpr> {
        let base = self.parse_primary()?;
        if matches!(self.peek(), Some(SymTok::Caret)) {
            self.pos += 1;
            let exp = self.parse_unary()?;
            Some(SymExpr::Pow(Box::new(base), Box::new(exp)))
        } else {
            Some(base)
        }
    }

    fn parse_primary(&mut self) -> Option<SymExpr> {
        let tok = self.peek()?.clone();
        self.pos += 1;
        match tok {
            SymTok::Num(n) => Some(SymExpr::Const(n)),
            SymTok::LParen => {
                let inner = self.parse_add()?;
                if !matches!(self.peek(), Some(SymTok::RParen)) {
                    return None;
                }
                self.pos += 1;
                Some(inner)
            }
            SymTok::Ident(name) => {
                if matches!(self.peek(), Some(SymTok::LParen)) && is_sym_func(&name) {
                    self.pos += 1;
                    let arg = self.parse_add()?;
                    if !matches!(self.peek(), Some(SymTok::RParen)) {
                        return None;
                    }
                    self.pos += 1;
                    Some(SymExpr::Func(name, Box::new(arg)))
                } else {
                    Some(SymExpr::Var(name))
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
    fn simplifies_arithmetic_and_like_terms() {
        let ast = parse_sym("2 + 3*4").unwrap();
        assert_eq!(format_sym(&simplify(&ast)), "14");

        let like_terms = parse_sym("2x + 3x + 0").unwrap();
        assert_eq!(format_sym(&simplify(&like_terms)), "5x");
    }

    #[test]
    fn computes_symbolic_derivatives() {
        let poly = parse_sym("x^3 + 2x").unwrap();
        let deriv = simplify(&derivative(&poly, "x"));
        assert_eq!(format_sym(&deriv), "3x^2 + 2");

        let trig = parse_sym("sin(x^2)").unwrap();
        let d_trig = simplify(&derivative(&trig, "x"));
        assert_eq!(format_sym(&d_trig), "cos(x^2)*2x");
    }

    #[test]
    fn solves_linear_and_quadratic_equations() {
        let lin = solve_linear_or_quadratic("2x + 6", "0", "x").unwrap();
        assert_eq!(lin, "x = -3");

        let quad = solve_linear_or_quadratic("x^2 - 5x + 6", "0", "x").unwrap();
        assert_eq!(quad, "x_1 = 2, x_2 = 3");
    }
}
