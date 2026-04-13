use std::borrow::Cow;

use crate::ast::{
    AttrExpr, Def, DomExpr, ElementExpr, FragmentExpr, Param, ParamKind, Program, ScalarExpr,
};
use crate::diag::Diagnostic;
use crate::span::Span;

pub struct Parser<'src> {
    src: &'src str,
    pos: usize,
}

impl<'src> Parser<'src> {
    pub fn new(src: &'src str) -> Self {
        Self { src, pos: 0 }
    }

    pub fn parse_program(mut self) -> Result<Program<'src>, Diagnostic> {
        let mut program = Program::default();

        while {
            self.skip_ws_and_comments();
            !self.eof()
        } {
            if self.starts_keyword("def") {
                program.defs.push(self.parse_def()?);
            } else {
                program.roots.push(self.parse_dom_expr()?);
            }
            self.skip_ws_and_comments();
        }

        Ok(program)
    }

    fn parse_def(&mut self) -> Result<Def<'src>, Diagnostic> {
        let start = self.pos;
        self.expect_keyword("def")?;
        self.skip_ws_and_comments();

        let (name, name_span) = self.parse_ident()?;
        self.skip_ws_and_comments();

        let params = self.parse_param_list()?;
        self.skip_ws_and_comments();

        self.expect_char('{')?;
        self.skip_ws_and_comments();

        self.expect_keyword("return")?;
        self.skip_ws_and_comments();

        let body = if self.peek_char() == Some('{') {
            self.parse_fragment()?
        } else {
            self.parse_dom_expr()?
        };

        self.skip_ws_and_comments();
        self.expect_char('}')?;

        Ok(Def {
            name,
            name_span,
            params,
            body,
            span: Span::new(start, self.pos),
        })
    }

    fn parse_param_list(&mut self) -> Result<Vec<Param<'src>>, Diagnostic> {
        self.expect_char('(')?;
        let mut params = Vec::new();

        loop {
            self.skip_ws_and_comments();
            if self.peek_char() == Some(')') {
                self.bump_char();
                break;
            }

            let (name, span) = self.parse_ident()?;
            let kind = if name == "slot" {
                ParamKind::Slot
            } else {
                ParamKind::Attr
            };
            params.push(Param { name, span, kind });

            self.skip_ws_and_comments();
            match self.peek_char() {
                Some(',') => {
                    self.bump_char();
                }
                Some(')') => {
                    self.bump_char();
                    break;
                }
                _ => {
                    return Err(self.error("MX001", "expected ',' or ')' in parameter list"));
                }
            }
        }

        Ok(params)
    }

    fn parse_dom_expr(&mut self) -> Result<DomExpr<'src>, Diagnostic> {
        self.skip_ws_and_comments();

        match self.peek_char() {
            Some('{') => self.parse_fragment(),
            Some('"') => Ok(DomExpr::Text(self.parse_string_scalar()?)),
            Some(ch) if is_ident_start(ch) => {
                let (name, name_span) = self.parse_ident()?;
                let next = self.peek_after_inline_ws();

                if name == "slot" && next != Some('(') && next != Some('{') {
                    return Ok(DomExpr::Slot { span: name_span });
                }

                if next == Some('(') || next == Some('{') {
                    let element = self.parse_element_after_name(name, name_span)?;
                    Ok(DomExpr::Element(element))
                } else {
                    Ok(DomExpr::Text(ScalarExpr::Var {
                        name,
                        span: name_span,
                    }))
                }
            }
            Some(_) => Ok(DomExpr::Text(self.parse_raw_text_line()?)),
            None => Err(self.error("MX001", "unexpected end of input")),
        }
    }

    fn parse_fragment(&mut self) -> Result<DomExpr<'src>, Diagnostic> {
        let start = self.pos;
        self.expect_char('{')?;
        let mut children = Vec::new();

        loop {
            self.skip_ws_and_comments();

            if self.peek_char() == Some('}') {
                self.bump_char();
                break;
            }

            if self.eof() {
                return Err(Diagnostic::error(
                    "MX001",
                    Span::point(start),
                    "unclosed fragment block",
                ));
            }

            children.push(self.parse_dom_expr()?);
            self.skip_ws_and_comments();
        }

        Ok(DomExpr::Fragment(FragmentExpr {
            children,
            span: Span::new(start, self.pos),
        }))
    }

    fn parse_element_after_name(
        &mut self,
        name: &'src str,
        name_span: Span,
    ) -> Result<ElementExpr<'src>, Diagnostic> {
        self.skip_inline_ws();

        let attrs = if self.peek_char() == Some('(') {
            self.parse_attr_list()?
        } else {
            Vec::new()
        };

        self.skip_inline_ws();

        let children = if self.peek_char() == Some('{') {
            match self.parse_fragment()? {
                DomExpr::Fragment(fragment) => fragment.children,
                _ => unreachable!("fragment parser must return fragment"),
            }
        } else {
            Vec::new()
        };

        Ok(ElementExpr {
            name,
            name_span,
            attrs,
            children,
            span: Span::new(name_span.start, self.pos),
        })
    }

    fn parse_attr_list(&mut self) -> Result<Vec<AttrExpr<'src>>, Diagnostic> {
        self.expect_char('(')?;
        let mut attrs = Vec::new();

        loop {
            self.skip_ws_and_comments();
            if self.peek_char() == Some(')') {
                self.bump_char();
                break;
            }

            let (name, name_span) = self.parse_ident()?;
            self.skip_ws_and_comments();
            self.expect_char('=')?;
            self.skip_ws_and_comments();
            let value = self.parse_scalar_expr()?;

            attrs.push(AttrExpr {
                name,
                name_span,
                value,
            });

            self.skip_ws_and_comments();
            match self.peek_char() {
                Some(',') => {
                    self.bump_char();
                }
                Some(')') => {
                    self.bump_char();
                    break;
                }
                _ => {
                    return Err(self.error("MX001", "expected ',' or ')' in attribute list"));
                }
            }
        }

        Ok(attrs)
    }

    fn parse_scalar_expr(&mut self) -> Result<ScalarExpr<'src>, Diagnostic> {
        self.skip_ws_and_comments();

        match self.peek_char() {
            Some('"') => self.parse_string_scalar(),
            Some(ch) if is_ident_start(ch) => {
                let (name, span) = self.parse_ident()?;
                Ok(ScalarExpr::Var { name, span })
            }
            Some(_) => self.parse_raw_scalar_until(&[',', ')']),
            None => Err(self.error("MX001", "unexpected end of scalar expression")),
        }
    }

    fn parse_string_scalar(&mut self) -> Result<ScalarExpr<'src>, Diagnostic> {
        let start_quote = self.pos;
        self.expect_char('"')?;
        let content_start = self.pos;

        let mut has_escape = false;
        while let Some(ch) = self.peek_char() {
            match ch {
                '\\' => {
                    has_escape = true;
                    self.bump_char();
                    if self.peek_char().is_none() {
                        return Err(self.error("MX001", "unfinished escape sequence"));
                    }
                    self.bump_char();
                }
                '"' => {
                    let content_end = self.pos;
                    self.bump_char();
                    let span = Span::new(start_quote, self.pos);
                    let raw = &self.src[content_start..content_end];

                    if has_escape {
                        let unescaped = unescape_string(raw).map_err(|message| {
                            Diagnostic::error(
                                "MX001",
                                span,
                                format!("invalid string literal: {message}"),
                            )
                        })?;
                        return Ok(ScalarExpr::Literal {
                            value: Cow::Owned(unescaped),
                            span,
                        });
                    }

                    return Ok(ScalarExpr::Literal {
                        value: Cow::Borrowed(raw),
                        span,
                    });
                }
                _ => self.bump_char(),
            }
        }

        Err(Diagnostic::error(
            "MX001",
            Span::point(start_quote),
            "unterminated string literal",
        ))
    }

    fn parse_raw_scalar_until(
        &mut self,
        terminators: &[char],
    ) -> Result<ScalarExpr<'src>, Diagnostic> {
        let start = self.pos;
        while let Some(ch) = self.peek_char() {
            if terminators.contains(&ch) {
                break;
            }
            self.bump_char();
        }

        let (value, span) = self.trimmed_slice(start, self.pos).ok_or_else(|| {
            Diagnostic::error("MX001", Span::point(start), "empty scalar expression")
        })?;

        Ok(ScalarExpr::Literal {
            value: Cow::Borrowed(value),
            span,
        })
    }

    fn parse_raw_text_line(&mut self) -> Result<ScalarExpr<'src>, Diagnostic> {
        let start = self.pos;
        while let Some(ch) = self.peek_char() {
            if ch == '\n' || ch == '\r' || ch == '}' {
                break;
            }
            self.bump_char();
        }

        let (value, span) = self
            .trimmed_slice(start, self.pos)
            .ok_or_else(|| Diagnostic::error("MX001", Span::point(start), "empty text node"))?;

        Ok(ScalarExpr::Literal {
            value: Cow::Borrowed(value),
            span,
        })
    }

    fn parse_ident(&mut self) -> Result<(&'src str, Span), Diagnostic> {
        let start = self.pos;

        match self.peek_char() {
            Some(ch) if is_ident_start(ch) => self.bump_char(),
            _ => {
                return Err(self.error("MX001", "expected identifier"));
            }
        }

        while let Some(ch) = self.peek_char() {
            if is_ident_continue(ch) {
                self.bump_char();
            } else {
                break;
            }
        }

        Ok((&self.src[start..self.pos], Span::new(start, self.pos)))
    }

    fn trimmed_slice(&self, start: usize, end: usize) -> Option<(&'src str, Span)> {
        let raw = &self.src[start..end];
        let trimmed_start = raw.find(|ch: char| !ch.is_whitespace())?;
        let trimmed_end_start = raw.rfind(|ch: char| !ch.is_whitespace())?;
        let trimmed_end = trimmed_end_start + raw[trimmed_end_start..].chars().next()?.len_utf8();
        let slice_start = start + trimmed_start;
        let slice_end = start + trimmed_end;
        Some((
            &self.src[slice_start..slice_end],
            Span::new(slice_start, slice_end),
        ))
    }

    fn starts_keyword(&self, keyword: &str) -> bool {
        if !self.src[self.pos..].starts_with(keyword) {
            return false;
        }

        let end = self.pos + keyword.len();
        match self.src[end..].chars().next() {
            Some(ch) if is_ident_continue(ch) => false,
            _ => true,
        }
    }

    fn expect_keyword(&mut self, keyword: &str) -> Result<(), Diagnostic> {
        if self.starts_keyword(keyword) {
            self.pos += keyword.len();
            Ok(())
        } else {
            Err(self.error("MX001", format!("expected keyword '{keyword}'")))
        }
    }

    fn expect_char(&mut self, expected: char) -> Result<(), Diagnostic> {
        match self.peek_char() {
            Some(ch) if ch == expected => {
                self.bump_char();
                Ok(())
            }
            Some(ch) => Err(Diagnostic::error(
                "MX001",
                Span::point(self.pos),
                format!("expected '{expected}', found '{ch}'"),
            )),
            None => Err(Diagnostic::error(
                "MX001",
                Span::point(self.pos),
                format!("expected '{expected}', found end of input"),
            )),
        }
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            let before = self.pos;
            self.skip_ws();
            self.skip_line_comment();
            if self.pos == before {
                break;
            }
        }
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.peek_char() {
            if ch.is_whitespace() {
                self.bump_char();
            } else {
                break;
            }
        }
    }

    fn skip_inline_ws(&mut self) {
        while let Some(ch) = self.peek_char() {
            if ch == ' ' || ch == '\t' {
                self.bump_char();
            } else {
                break;
            }
        }
    }

    fn skip_line_comment(&mut self) {
        if self.src[self.pos..].starts_with("//") {
            while let Some(ch) = self.peek_char() {
                self.bump_char();
                if ch == '\n' {
                    break;
                }
            }
        }
    }

    fn peek_after_inline_ws(&self) -> Option<char> {
        let mut index = self.pos;
        while let Some(ch) = self.src[index..].chars().next() {
            if ch == ' ' || ch == '\t' {
                index += ch.len_utf8();
            } else {
                return Some(ch);
            }
        }
        None
    }

    fn peek_char(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn bump_char(&mut self) {
        if let Some(ch) = self.peek_char() {
            self.pos += ch.len_utf8();
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn error(&self, code: &'static str, message: impl Into<String>) -> Diagnostic {
        Diagnostic::error(code, Span::point(self.pos), message)
    }
}

fn unescape_string(raw: &str) -> Result<String, &'static str> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();

    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }

        let escaped = chars.next().ok_or("unfinished escape")?;
        match escaped {
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            _ => return Err("unknown escape"),
        }
    }

    Ok(out)
}

fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphabetic()
}

fn is_ident_continue(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphanumeric()
}
