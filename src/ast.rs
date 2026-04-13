use std::borrow::Cow;

use crate::span::Span;

#[derive(Debug, Clone)]
pub enum ScalarExpr<'src> {
    Literal { value: Cow<'src, str>, span: Span },
    Var { name: &'src str, span: Span },
}

impl<'src> ScalarExpr<'src> {
    pub fn span(&self) -> Span {
        match self {
            Self::Literal { span, .. } | Self::Var { span, .. } => *span,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AttrExpr<'src> {
    pub name: &'src str,
    pub name_span: Span,
    pub value: ScalarExpr<'src>,
}

impl<'src> AttrExpr<'src> {
    pub fn span(&self) -> Span {
        self.name_span.merge(self.value.span())
    }
}

#[derive(Debug, Clone)]
pub struct FragmentExpr<'src> {
    pub children: Vec<DomExpr<'src>>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ElementExpr<'src> {
    pub name: &'src str,
    pub name_span: Span,
    pub attrs: Vec<AttrExpr<'src>>,
    pub children: Vec<DomExpr<'src>>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum DomExpr<'src> {
    Element(ElementExpr<'src>),
    Text(ScalarExpr<'src>),
    Fragment(FragmentExpr<'src>),
    Slot { span: Span },
}

impl<'src> DomExpr<'src> {
    pub fn span(&self) -> Span {
        match self {
            Self::Element(expr) => expr.span,
            Self::Text(expr) => expr.span(),
            Self::Fragment(expr) => expr.span,
            Self::Slot { span } => *span,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    Attr,
    Slot,
}

#[derive(Debug, Clone)]
pub struct Param<'src> {
    pub name: &'src str,
    pub span: Span,
    pub kind: ParamKind,
}

#[derive(Debug, Clone)]
pub struct Def<'src> {
    pub name: &'src str,
    pub name_span: Span,
    pub params: Vec<Param<'src>>,
    pub body: DomExpr<'src>,
    pub span: Span,
}

impl<'src> Def<'src> {
    pub fn has_slot_param(&self) -> bool {
        self.params
            .iter()
            .any(|param| param.kind == ParamKind::Slot)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Program<'src> {
    pub defs: Vec<Def<'src>>,
    pub roots: Vec<DomExpr<'src>>,
}
