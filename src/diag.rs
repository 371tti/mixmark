use std::fmt::{self, Write};

use crate::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Error => f.write_str("error"),
            Self::Warning => f.write_str("warning"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub note: Option<String>,
}

impl Diagnostic {
    pub fn error(code: &'static str, span: Span, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            code,
            message: message.into(),
            span,
            note: None,
        }
    }

    pub fn warning(code: &'static str, span: Span, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            message: message.into(),
            span,
            note: None,
        }
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn render(&self, source: &str) -> String {
        let (line_no, column_no, line_text, line_start, line_end) = locate(source, self.span.start);
        let highlight_start = self.span.start.clamp(line_start, line_end);
        let highlight_end = self
            .span
            .end
            .max(self.span.start + 1)
            .clamp(highlight_start, line_end);
        let gutter_width = line_no.to_string().len();
        let padding = " ".repeat(column_no.saturating_sub(1));
        let caret_width = source[highlight_start..highlight_end]
            .chars()
            .count()
            .max(1);
        let marker = format!("{padding}{}", "^".repeat(caret_width));

        let mut out = String::new();
        let _ = writeln!(
            out,
            "{}[{}] at {}:{}: {}",
            self.severity, self.code, line_no, column_no, self.message
        );
        let _ = writeln!(
            out,
            "{:>width$} | {}",
            line_no,
            line_text,
            width = gutter_width
        );
        let _ = write!(out, "{:>width$} | {}", "", marker, width = gutter_width);

        if let Some(note) = &self.note {
            let _ = write!(out, "\nnote: {}", note);
        }

        out
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiagnosticBag {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticBag {
    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    pub fn error(&mut self, code: &'static str, span: Span, message: impl Into<String>) {
        self.push(Diagnostic::error(code, span, message));
    }

    pub fn warning(&mut self, code: &'static str, span: Span, message: impl Into<String>) {
        self.push(Diagnostic::warning(code, span, message));
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    pub fn into_build_result<'src>(
        self,
        source: &'src str,
    ) -> Result<Vec<Diagnostic>, BuildError<'src>> {
        if self.has_errors() {
            Err(BuildError::new(source, self.diagnostics))
        } else {
            Ok(self.diagnostics)
        }
    }
}

#[derive(Debug, Clone)]
pub struct BuildError<'src> {
    source: &'src str,
    diagnostics: Vec<Diagnostic>,
}

impl<'src> BuildError<'src> {
    pub fn new(source: &'src str, diagnostics: Vec<Diagnostic>) -> Self {
        Self {
            source,
            diagnostics,
        }
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}

impl fmt::Display for BuildError<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, diagnostic) in self.diagnostics.iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
                writeln!(f)?;
            }
            write!(f, "{}", diagnostic.render(self.source))?;
        }
        Ok(())
    }
}

impl std::error::Error for BuildError<'_> {}

fn locate(source: &str, pos: usize) -> (usize, usize, &str, usize, usize) {
    let clamped = pos.min(source.len());
    let mut line_no = 1;
    let mut line_start = 0;

    for (index, ch) in source.char_indices() {
        if index >= clamped {
            break;
        }
        if ch == '\n' {
            line_no += 1;
            line_start = index + ch.len_utf8();
        }
    }

    let line_end = source[line_start..]
        .find('\n')
        .map(|offset| line_start + offset)
        .unwrap_or(source.len());
    let column_no = source[line_start..clamped].chars().count() + 1;

    (
        line_no,
        column_no,
        &source[line_start..line_end],
        line_start,
        line_end,
    )
}
