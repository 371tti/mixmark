use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

use crate::ast::{DomExpr, ElementExpr, Program, ScalarExpr};
use crate::render::render_html;

#[derive(Debug, Clone)]
pub enum DomNode<'src> {
    Element(DomElement<'src>),
    Text(Cow<'src, str>),
}

#[derive(Debug, Clone)]
pub struct DomElement<'src> {
    pub name: &'src str,
    pub attrs: Vec<(&'src str, Cow<'src, str>)>,
    pub children: Vec<DomNode<'src>>,
}

#[derive(Debug, Clone)]
pub struct ComponentSignature<'src> {
    pub index: usize,
    pub attr_params: Vec<&'src str>,
    pub has_slot: bool,
}

#[derive(Debug, Clone)]
pub struct Engine<'src> {
    program: Program<'src>,
    definitions: HashMap<&'src str, ComponentSignature<'src>>,
}

impl<'src> Engine<'src> {
    pub fn new(
        program: Program<'src>,
        definitions: HashMap<&'src str, ComponentSignature<'src>>,
    ) -> Self {
        Self {
            program,
            definitions,
        }
    }

    pub fn expand(&self) -> Result<Vec<DomNode<'src>>, RenderError> {
        let mut out = Vec::with_capacity(self.program.roots.len());
        let scope = Bindings::default();

        for root in &self.program.roots {
            self.expand_expr(root, &scope, &[], &mut out)?;
        }

        Ok(out)
    }

    pub fn render_html(&self) -> Result<String, RenderError> {
        let dom = self.expand()?;
        Ok(render_html(&dom))
    }

    fn expand_expr(
        &self,
        expr: &DomExpr<'src>,
        scope: &Bindings<'src>,
        slot: &[DomNode<'src>],
        out: &mut Vec<DomNode<'src>>,
    ) -> Result<(), RenderError> {
        match expr {
            DomExpr::Text(expr) => {
                out.push(DomNode::Text(self.eval_scalar(expr, scope)?));
            }
            DomExpr::Fragment(fragment) => {
                for child in &fragment.children {
                    self.expand_expr(child, scope, slot, out)?;
                }
            }
            DomExpr::Slot { .. } => out.extend(slot.iter().cloned()),
            DomExpr::Element(call) => {
                if let Some(signature) = self.definitions.get(call.name) {
                    self.invoke_component(signature, call, scope, slot, out)?;
                } else {
                    let mut attrs = Vec::with_capacity(call.attrs.len());
                    for attr in &call.attrs {
                        attrs.push((attr.name, self.eval_scalar(&attr.value, scope)?));
                    }

                    let mut children = Vec::with_capacity(call.children.len());
                    for child in &call.children {
                        self.expand_expr(child, scope, slot, &mut children)?;
                    }

                    out.push(DomNode::Element(DomElement {
                        name: call.name,
                        attrs,
                        children,
                    }));
                }
            }
        }

        Ok(())
    }

    fn invoke_component(
        &self,
        signature: &ComponentSignature<'src>,
        call: &ElementExpr<'src>,
        caller_scope: &Bindings<'src>,
        caller_slot: &[DomNode<'src>],
        out: &mut Vec<DomNode<'src>>,
    ) -> Result<(), RenderError> {
        let def = &self.program.defs[signature.index];
        let mut callee_scope = Bindings::with_capacity(signature.attr_params.len());

        for &param in &signature.attr_params {
            let attr = call
                .attrs
                .iter()
                .find(|attr| attr.name == param)
                .ok_or_else(|| RenderError::MissingArgument {
                    component: def.name.to_string(),
                    param: param.to_string(),
                })?;

            callee_scope.insert(param, self.eval_scalar(&attr.value, caller_scope)?);
        }

        let mut slot_nodes = Vec::with_capacity(call.children.len());
        for child in &call.children {
            self.expand_expr(child, caller_scope, caller_slot, &mut slot_nodes)?;
        }

        self.expand_expr(&def.body, &callee_scope, &slot_nodes, out)
    }

    fn eval_scalar(
        &self,
        expr: &ScalarExpr<'src>,
        scope: &Bindings<'src>,
    ) -> Result<Cow<'src, str>, RenderError> {
        match expr {
            ScalarExpr::Literal { value, .. } => Ok(value.clone()),
            ScalarExpr::Var { name, .. } => {
                scope
                    .get(name)
                    .cloned()
                    .ok_or_else(|| RenderError::MissingBinding {
                        name: (*name).to_string(),
                    })
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum RenderError {
    MissingBinding { name: String },
    MissingArgument { component: String, param: String },
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingBinding { name } => write!(f, "missing binding for variable `{name}`"),
            Self::MissingArgument { component, param } => {
                write!(f, "missing argument `{param}` for component `{component}`")
            }
        }
    }
}

impl std::error::Error for RenderError {}

#[derive(Debug, Clone, Default)]
struct Bindings<'src> {
    values: HashMap<&'src str, Cow<'src, str>>,
}

impl<'src> Bindings<'src> {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            values: HashMap::with_capacity(capacity),
        }
    }

    fn insert(&mut self, name: &'src str, value: Cow<'src, str>) {
        self.values.insert(name, value);
    }

    fn get(&self, name: &str) -> Option<&Cow<'src, str>> {
        self.values.get(name)
    }
}
