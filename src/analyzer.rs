use std::collections::{HashMap, HashSet};

use crate::ast::{Def, DomExpr, ElementExpr, ParamKind, Program, ScalarExpr};
use crate::diag::{BuildError, Diagnostic, DiagnosticBag};
use crate::engine::ComponentSignature;

pub struct Analysis<'src> {
    pub definitions: HashMap<&'src str, ComponentSignature<'src>>,
    pub warnings: Vec<Diagnostic>,
}

pub fn analyze<'src>(
    program: &Program<'src>,
    source: &'src str,
) -> Result<Analysis<'src>, BuildError<'src>> {
    let mut diagnostics = DiagnosticBag::default();
    let definitions = collect_definitions(program, &mut diagnostics);

    for def in &program.defs {
        analyze_def(def, &definitions, &mut diagnostics);
    }

    let empty_scope = HashMap::new();
    let mut root_usage = Usage::default();
    for root in &program.roots {
        analyze_dom_expr(
            root,
            &definitions,
            &empty_scope,
            &mut diagnostics,
            &mut root_usage,
        );
    }

    let warnings = diagnostics.into_build_result(source)?;
    Ok(Analysis {
        definitions,
        warnings,
    })
}

fn collect_definitions<'src>(
    program: &Program<'src>,
    diagnostics: &mut DiagnosticBag,
) -> HashMap<&'src str, ComponentSignature<'src>> {
    let mut definitions = HashMap::with_capacity(program.defs.len());
    let mut def_spans = HashMap::with_capacity(program.defs.len());

    for (index, def) in program.defs.iter().enumerate() {
        if let Some(previous) = def_spans.insert(def.name, def.name_span) {
            diagnostics.push(
                Diagnostic::error(
                    "MX100",
                    def.name_span,
                    format!("duplicate definition `{}`", def.name),
                )
                .with_note(format!(
                    "the previous definition starts at byte {}",
                    previous.start
                )),
            );
            continue;
        }

        definitions.insert(
            def.name,
            ComponentSignature {
                index,
                attr_params: def
                    .params
                    .iter()
                    .filter(|param| param.kind == ParamKind::Attr)
                    .map(|param| param.name)
                    .collect(),
                has_slot: def.has_slot_param(),
            },
        );
    }

    definitions
}

fn analyze_def<'src>(
    def: &Def<'src>,
    definitions: &HashMap<&'src str, ComponentSignature<'src>>,
    diagnostics: &mut DiagnosticBag,
) {
    let mut scope = HashMap::with_capacity(def.params.len());

    for (index, param) in def.params.iter().enumerate() {
        if scope.insert(param.name, param.kind).is_some() {
            diagnostics.push(
                Diagnostic::error(
                    "MX101",
                    param.span,
                    format!(
                        "duplicate parameter `{}` in component `{}`",
                        param.name, def.name
                    ),
                )
                .with_note("parameter names must be unique inside a definition"),
            );
            continue;
        }

        if param.kind == ParamKind::Slot && index != 0 {
            diagnostics.push(
                Diagnostic::error(
                    "MX102",
                    param.span,
                    format!(
                        "`slot` must be the first parameter in component `{}`",
                        def.name
                    ),
                )
                .with_note("treat `slot` like a special receiver argument, similar to `self`"),
            );
        }
    }

    let mut usage = Usage::default();
    analyze_dom_expr(&def.body, definitions, &scope, diagnostics, &mut usage);

    let mut reported = HashSet::new();
    for param in &def.params {
        if !reported.insert(param.name) {
            continue;
        }

        match param.kind {
            ParamKind::Attr if !usage.used_attrs.contains(param.name) => diagnostics.warning(
                "MX200",
                param.span,
                format!(
                    "parameter `{}` in component `{}` is never used",
                    param.name, def.name
                ),
            ),
            ParamKind::Slot if !usage.used_slot => diagnostics.warning(
                "MX201",
                param.span,
                format!(
                    "component `{}` declares `slot` but never renders it",
                    def.name
                ),
            ),
            _ => {}
        }
    }
}

fn analyze_dom_expr<'src>(
    expr: &DomExpr<'src>,
    definitions: &HashMap<&'src str, ComponentSignature<'src>>,
    scope: &HashMap<&'src str, ParamKind>,
    diagnostics: &mut DiagnosticBag,
    usage: &mut Usage<'src>,
) {
    match expr {
        DomExpr::Text(expr) => analyze_scalar_expr(expr, scope, diagnostics, usage),
        DomExpr::Fragment(fragment) => {
            for child in &fragment.children {
                analyze_dom_expr(child, definitions, scope, diagnostics, usage);
            }
        }
        DomExpr::Slot { span } => match scope.get("slot") {
            Some(ParamKind::Slot) => usage.used_slot = true,
            _ => diagnostics.push(
                Diagnostic::error(
                    "MX103",
                    *span,
                    "`slot` is used here but this component does not declare it",
                )
                .with_note("declare `slot` explicitly in `def name(slot, ...)` before using it"),
            ),
        },
        DomExpr::Element(element) => {
            validate_attributes(element, diagnostics);

            if let Some(signature) = definitions.get(element.name) {
                validate_component_call(element, signature, diagnostics);
            }

            for attr in &element.attrs {
                analyze_scalar_expr(&attr.value, scope, diagnostics, usage);
            }

            for child in &element.children {
                analyze_dom_expr(child, definitions, scope, diagnostics, usage);
            }
        }
    }
}

fn analyze_scalar_expr<'src>(
    expr: &ScalarExpr<'src>,
    scope: &HashMap<&'src str, ParamKind>,
    diagnostics: &mut DiagnosticBag,
    usage: &mut Usage<'src>,
) {
    let ScalarExpr::Var { name, span } = expr else {
        return;
    };

    match scope.get(name) {
        Some(ParamKind::Attr) => {
            usage.used_attrs.insert(name);
        }
        Some(ParamKind::Slot) => diagnostics.push(
            Diagnostic::error("MX104", *span, "`slot` cannot be used as a scalar value")
                .with_note("use bare `slot` inside a block when you want to render child nodes"),
        ),
        None => diagnostics.error("MX105", *span, format!("unknown variable `{name}`")),
    }
}

fn validate_attributes<'src>(element: &ElementExpr<'src>, diagnostics: &mut DiagnosticBag) {
    let mut seen = HashSet::with_capacity(element.attrs.len());

    for attr in &element.attrs {
        if !seen.insert(attr.name) {
            diagnostics.push(
                Diagnostic::error(
                    "MX106",
                    attr.name_span,
                    format!("duplicate attribute `{}` on `{}`", attr.name, element.name),
                )
                .with_note("each attribute or argument name may only appear once"),
            );
        }
    }
}

fn validate_component_call<'src>(
    element: &ElementExpr<'src>,
    signature: &ComponentSignature<'src>,
    diagnostics: &mut DiagnosticBag,
) {
    let provided: HashSet<&str> = element.attrs.iter().map(|attr| attr.name).collect();

    for attr in &element.attrs {
        if !signature.attr_params.contains(&attr.name) {
            let mut diagnostic = Diagnostic::error(
                "MX107",
                attr.name_span,
                format!(
                    "unexpected argument `{}` for component `{}`",
                    attr.name, element.name
                ),
            );

            if attr.name == "slot" && signature.has_slot {
                diagnostic = diagnostic
                    .with_note("pass slot content as child nodes, not as a `slot=...` attribute");
            }

            diagnostics.push(diagnostic);
        }
    }

    for param in &signature.attr_params {
        if !provided.contains(param) {
            diagnostics.error(
                "MX108",
                element.name_span,
                format!(
                    "missing argument `{}` for component `{}`",
                    param, element.name
                ),
            );
        }
    }

    if !signature.has_slot && !element.children.is_empty() {
        diagnostics.warning(
            "MX202",
            element.span,
            format!(
                "children passed to component `{}` will be ignored because it does not declare `slot`",
                element.name
            ),
        );
    }
}

#[derive(Debug, Default)]
struct Usage<'src> {
    used_attrs: HashSet<&'src str>,
    used_slot: bool,
}
