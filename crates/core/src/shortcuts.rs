use crate::ast::{BigOpKind, ExprNode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutResult {
    pub text: String,
    pub cursor: usize,
    pub toggled_mode: bool,
}

const DOUBLE_GREEK: &[(&str, &str)] = &[
    ("aa", "α"),
    ("bb", "β"),
    ("gg", "γ"),
    ("dd", "δ"),
    ("ee", "ε"),
    ("zz", "ζ"),
    ("hh", "η"),
    ("tt", "θ"),
    ("ii", "ι"),
    ("kk", "κ"),
    ("ll", "λ"),
    ("mm", "μ"),
    ("nn", "ν"),
    ("xx", "ξ"),
    ("pp", "π"),
    ("rr", "ρ"),
    ("ss", "σ"),
    ("uu", "υ"),
    ("ff", "φ"),
    ("cc", "χ"),
    ("yy", "ψ"),
    ("oo", "ω"),
    ("GG", "Γ"),
    ("DD", "Δ"),
    ("TT", "Θ"),
    ("LL", "Λ"),
    ("PP", "Π"),
    ("SS", "Σ"),
    ("FF", "Φ"),
    ("OO", "Ω"),
];

const OPERATOR_SHORTCUTS: &[(&str, &str)] = &[
    ("<=", "≤"),
    (">=", "≥"),
    ("/=", "≠"),
    ("!=", "≠"),
    ("+-", "±"),
    ("-+", "∓"),
    ("->", "→"),
    ("=>", "⇒"),
    ("<<", "≪"),
    (">>", "≫"),
    ("~=", "≈"),
    ("@", "∞"),
];

pub fn apply_typing_shortcuts(input: &str, cursor_bytes: usize, is_math: bool) -> ShortcutResult {
    let cursor = cursor_bytes.min(input.len());
    let before = &input[..cursor];
    let after = &input[cursor..];

    if let Some(stripped) = before.strip_suffix("//") {
        let mut next = String::with_capacity(stripped.len() + after.len());
        next.push_str(stripped);
        next.push_str(after);
        return ShortcutResult {
            text: next,
            cursor: stripped.len(),
            toggled_mode: true,
        };
    }

    if !is_math {
        return ShortcutResult {
            text: input.to_string(),
            cursor,
            toggled_mode: false,
        };
    }

    for &(seq, sym) in OPERATOR_SHORTCUTS {
        if let Some(prefix) = before.strip_suffix(seq) {
            let mut next = String::with_capacity(prefix.len() + sym.len() + after.len());
            next.push_str(prefix);
            next.push_str(sym);
            next.push_str(after);
            return ShortcutResult {
                text: next,
                cursor: prefix.len() + sym.len(),
                toggled_mode: false,
            };
        }
    }

    if let Some(prefix) = before.strip_suffix('*') {
        if !prefix.ends_with('\\') {
            let mut next = String::with_capacity(prefix.len() + 2 + after.len());
            next.push_str(prefix);
            next.push('·');
            next.push_str(after);
            return ShortcutResult {
                text: next,
                cursor: prefix.len() + '·'.len_utf8(),
                toggled_mode: false,
            };
        }
    }

    if let Some(stem) = before.strip_suffix('#') {
        if !stem.ends_with('\\') {
            let token_start = stem
                .char_indices()
                .rev()
                .take_while(|&(_, ch)| {
                    ch.is_alphanumeric() || ch == '_' || ch == '(' || ch == ')'
                })
                .last()
                .map(|(idx, _)| idx);

            if let Some(start) = token_start {
                let prefix = &stem[..start];
                let token = &stem[start..];
                let inserted = format!("\\frac{{{token}}}{{}}");
                let new_cursor = prefix.len() + inserted.len() - 1;
                let mut next = String::with_capacity(prefix.len() + inserted.len() + after.len());
                next.push_str(prefix);
                next.push_str(&inserted);
                next.push_str(after);
                return ShortcutResult {
                    text: next,
                    cursor: new_cursor,
                    toggled_mode: false,
                };
            }
            let inserted = "\\frac{}{}";
            let new_cursor = stem.len() + "\\frac{".len();
            let mut next = String::with_capacity(stem.len() + inserted.len() + after.len());
            next.push_str(stem);
            next.push_str(inserted);
            next.push_str(after);
            return ShortcutResult {
                text: next,
                cursor: new_cursor,
                toggled_mode: false,
            };
        }
    }

    if before.len() >= 2 && before.is_char_boundary(before.len() - 2) {
        let last_two = &before[before.len() - 2..];
        let prefix = &before[..before.len() - 2];
        let prev_char = prefix.chars().next_back();
        let valid_boundary = prev_char.is_none_or(|c| !c.is_ascii_alphabetic() && c != '\\');
        if valid_boundary {
            for &(pair, greek) in DOUBLE_GREEK {
                if last_two == pair {
                    let mut next = String::with_capacity(prefix.len() + greek.len() + after.len());
                    next.push_str(prefix);
                    next.push_str(greek);
                    next.push_str(after);
                    return ShortcutResult {
                        text: next,
                        cursor: prefix.len() + greek.len(),
                        toggled_mode: false,
                    };
                }
            }
        }
    }

    ShortcutResult {
        text: input.to_string(),
        cursor,
        toggled_mode: false,
    }
}

pub fn parse_math_source(input: &str, is_math: bool) -> ExprNode {
    if !is_math {
        return ExprNode::Text(input.to_string());
    }
    let mut parser = Parser::new(input);
    parser.parse_sequence(None)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                self.bump();
            } else {
                break;
            }
        }
    }

    fn parse_sequence(&mut self, stop_at: Option<char>) -> ExprNode {
        let mut nodes = Vec::new();
        while let Some(ch) = self.peek() {
            if Some(ch) == stop_at {
                self.bump();
                break;
            }
            if ch.is_whitespace() {
                self.bump();
                continue;
            }
            if let Some(atom) = self.parse_postfixed_atom() {
                nodes.push(atom);
            }
        }
        if nodes.len() == 1 {
            nodes.remove(0)
        } else {
            ExprNode::Sequence(nodes)
        }
    }

    fn parse_postfixed_atom(&mut self) -> Option<ExprNode> {
        let mut base = self.parse_primary()?;
        loop {
            self.skip_whitespace();
            match self.peek() {
                Some('^') => {
                    self.bump();
                    let exp = self.parse_script_arg();
                    base = ExprNode::Power {
                        base: Box::new(base),
                        exp: Box::new(exp),
                    };
                }
                Some('_') => {
                    self.bump();
                    let sub = self.parse_script_arg();
                    base = ExprNode::Index {
                        base: Box::new(base),
                        sub: Box::new(sub),
                    };
                }
                _ => break,
            }
        }
        Some(base)
    }

    fn parse_script_arg(&mut self) -> ExprNode {
        self.skip_whitespace();
        if self.peek() == Some('{') {
            self.bump();
            return self.parse_sequence(Some('}'));
        }
        self.parse_primary().unwrap_or_else(ExprNode::empty)
    }

    fn parse_braced_or_single(&mut self) -> ExprNode {
        self.skip_whitespace();
        if self.peek() == Some('{') {
            self.bump();
            self.parse_sequence(Some('}'))
        } else {
            self.parse_primary().unwrap_or_else(ExprNode::empty)
        }
    }

    fn parse_primary(&mut self) -> Option<ExprNode> {
        self.skip_whitespace();
        let ch = self.peek()?;

        if ch == '\\' {
            return Some(self.parse_command());
        }

        if ch == '{' {
            self.bump();
            return Some(self.parse_sequence(Some('}')));
        }

        if ch == '(' || ch == '[' {
            let left = ch;
            let right = if ch == '(' { ')' } else { ']' };
            self.bump();
            let inner = self.parse_sequence(Some(right));
            return Some(ExprNode::Bracket {
                left,
                right,
                inner: Box::new(inner),
            });
        }

        if ch.is_ascii_digit() {
            let mut num = String::new();
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() || c == '.' {
                    num.push(c);
                    self.bump();
                } else {
                    break;
                }
            }
            return Some(ExprNode::Number(num));
        }

        if matches!(
            ch,
            '+' | '-'
                | '='
                | '·'
                | '≤'
                | '≥'
                | '≠'
                | '±'
                | '∓'
                | '→'
                | '⇒'
                | '≪'
                | '≫'
                | '≈'
                | ','
        ) {
            self.bump();
            return Some(ExprNode::Operator(ch.to_string()));
        }

        self.bump();
        Some(ExprNode::Symbol(ch.to_string()))
    }

    fn parse_command(&mut self) -> ExprNode {
        self.bump(); // consume '\'
        let mut cmd = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                cmd.push(c);
                self.bump();
            } else {
                break;
            }
        }

        if cmd.is_empty() {
            if let Some(esc) = self.bump() {
                return ExprNode::Symbol(esc.to_string());
            }
            return ExprNode::empty();
        }

        match cmd.as_str() {
            "frac" => {
                let num = self.parse_braced_or_single();
                let den = self.parse_braced_or_single();
                ExprNode::Fraction {
                    num: Box::new(num),
                    den: Box::new(den),
                }
            }
            "sqrt" => {
                self.skip_whitespace();
                let index = if self.peek() == Some('[') {
                    self.bump();
                    Some(Box::new(self.parse_sequence(Some(']'))))
                } else {
                    None
                };
                let radicand = self.parse_braced_or_single();
                ExprNode::Root {
                    index,
                    radicand: Box::new(radicand),
                }
            }
            "sum" | "prod" | "int" => {
                let kind = match cmd.as_str() {
                    "sum" => BigOpKind::Sum,
                    "prod" => BigOpKind::Product,
                    _ => BigOpKind::Integral,
                };
                let mut lower = None;
                let mut upper = None;
                loop {
                    self.skip_whitespace();
                    match self.peek() {
                        Some('_') if lower.is_none() => {
                            self.bump();
                            lower = Some(Box::new(self.parse_script_arg()));
                        }
                        Some('^') if upper.is_none() => {
                            self.bump();
                            upper = Some(Box::new(self.parse_script_arg()));
                        }
                        _ => break,
                    }
                }
                ExprNode::BigOp {
                    kind,
                    lower,
                    upper,
                    body: Box::new(ExprNode::empty()),
                }
            }
            "cdot" => ExprNode::Operator(String::from("·")),
            "times" => ExprNode::Operator(String::from("×")),
            "pm" => ExprNode::Operator(String::from("±")),
            "mp" => ExprNode::Operator(String::from("∓")),
            "le" => ExprNode::Operator(String::from("≤")),
            "ge" => ExprNode::Operator(String::from("≥")),
            "neq" => ExprNode::Operator(String::from("≠")),
            "to" => ExprNode::Operator(String::from("→")),
            "alpha" => ExprNode::Symbol(String::from("α")),
            "beta" => ExprNode::Symbol(String::from("β")),
            "gamma" => ExprNode::Symbol(String::from("γ")),
            "delta" => ExprNode::Symbol(String::from("δ")),
            "theta" => ExprNode::Symbol(String::from("θ")),
            "lambda" => ExprNode::Symbol(String::from("λ")),
            "mu" => ExprNode::Symbol(String::from("μ")),
            "pi" => ExprNode::Symbol(String::from("π")),
            "sigma" => ExprNode::Symbol(String::from("σ")),
            "omega" => ExprNode::Symbol(String::from("ω")),
            "infty" => ExprNode::Symbol(String::from("∞")),
            other => ExprNode::Symbol(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greek_double_stroke_expands_at_word_boundary() {
        let res = apply_typing_shortcuts("aa", 2, true);
        assert_eq!(res.text, "α");
        assert!(!res.toggled_mode);

        let inside_word = apply_typing_shortcuts("ball", 4, true);
        assert_eq!(inside_word.text, "ball");
    }

    #[test]
    fn hash_wraps_preceding_token_into_fraction() {
        let res = apply_typing_shortcuts("x+ab#", 5, true);
        assert_eq!(res.text, "x+\\frac{ab}{}");
        assert_eq!(res.cursor, "x+\\frac{ab}{".len());
    }

    #[test]
    fn double_slash_toggles_entry_mode() {
        let res = apply_typing_shortcuts("note//", 6, true);
        assert_eq!(res.text, "note");
        assert!(res.toggled_mode);
    }

    #[test]
    fn parses_power_index_and_fraction() {
        let ast = parse_math_source("x_1^2 + \\frac{a}{b}", true);
        match ast {
            ExprNode::Sequence(items) => {
                assert_eq!(items.len(), 3);
                assert!(matches!(items[0], ExprNode::Power { .. }));
                assert!(matches!(items[1], ExprNode::Operator(ref op) if op == "+"));
                assert!(matches!(items[2], ExprNode::Fraction { .. }));
            }
            other => panic!("unexpected AST: {other:?}"),
        }
    }
}
