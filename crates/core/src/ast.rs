use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BigOpKind {
    Sum,
    Product,
    Integral,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExprNode {
    Sequence(Vec<ExprNode>),
    Text(String),
    Number(String),
    Symbol(String),
    Operator(String),
    Fraction {
        num: Box<ExprNode>,
        den: Box<ExprNode>,
    },
    Root {
        index: Option<Box<ExprNode>>,
        radicand: Box<ExprNode>,
    },
    Power {
        base: Box<ExprNode>,
        exp: Box<ExprNode>,
    },
    Index {
        base: Box<ExprNode>,
        sub: Box<ExprNode>,
    },
    Bracket {
        left: char,
        right: char,
        inner: Box<ExprNode>,
    },
    BigOp {
        kind: BigOpKind,
        lower: Option<Box<ExprNode>>,
        upper: Option<Box<ExprNode>>,
        body: Box<ExprNode>,
    },
}

impl ExprNode {
    pub fn empty() -> Self {
        Self::Sequence(Vec::new())
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Sequence(items) => items.is_empty(),
            Self::Text(s) | Self::Number(s) | Self::Symbol(s) | Self::Operator(s) => s.is_empty(),
            _ => false,
        }
    }
}
