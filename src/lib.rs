pub mod analyzer;
pub mod ast;
pub mod diag;
pub mod engine;
pub mod parser;
pub mod render;
pub mod span;

use analyzer::analyze;
use diag::{BuildError, Diagnostic};
use engine::{Engine, RenderError};
use parser::Parser;

pub use diag::Severity;

#[derive(Debug)]
pub struct CompileOutput<'src> {
    source: &'src str,
    engine: Engine<'src>,
    warnings: Vec<Diagnostic>,
}

impl<'src> CompileOutput<'src> {
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    pub fn format_warning(&self, warning: &Diagnostic) -> String {
        warning.render(self.source)
    }

    pub fn render_html(&self) -> Result<String, RenderError> {
        self.engine.render_html()
    }
}

pub fn compile<'src>(source: &'src str) -> Result<CompileOutput<'src>, BuildError<'src>> {
    let program = Parser::new(source)
        .parse_program()
        .map_err(|diagnostic| BuildError::new(source, vec![diagnostic]))?;
    let analysis = analyze(&program, source)?;
    let engine = Engine::new(program, analysis.definitions);

    Ok(CompileOutput {
        source,
        engine,
        warnings: analysis.warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::compile;

    #[test]
    fn slot_parameter_is_declared_explicitly() {
        let compiled = compile(
            r#"
def note(slot, title) {
  return section(class="note") {
    h2 { title }
    slot
  }
}

note(title="補足") {
  p { "ここは差し込み本文" }
}
"#,
        )
        .expect("program should compile");

        assert!(compiled.warnings().is_empty());
        assert_eq!(
            compiled.render_html().expect("program should render"),
            "<section class=\"note\"><h2>補足</h2><p>ここは差し込み本文</p></section>"
        );
    }

    #[test]
    fn slot_requires_explicit_definition() {
        let error = compile(
            r#"
def note(title) {
  return section {
    slot
  }
}
"#,
        )
        .expect_err("slot without declaration must fail");

        assert!(error.to_string().contains("does not declare it"));
    }

    #[test]
    fn slot_must_be_the_first_parameter() {
        let error = compile(
            r#"
def note(title, slot) {
  return section {
    slot
  }
}
"#,
        )
        .expect_err("slot position must be validated");

        assert!(error.to_string().contains("must be the first parameter"));
    }

    #[test]
    fn children_without_slot_emit_a_warning() {
        let compiled = compile(
            r#"
def note(title) {
  return section {
    title
  }
}

note(title="補足") {
  p { "ここは無視される" }
}
"#,
        )
        .expect("program should compile with a warning");

        assert_eq!(compiled.warnings().len(), 1);
        assert!(
            compiled
                .format_warning(&compiled.warnings()[0])
                .contains("will be ignored")
        );
    }
}
