use crate::{Diagnostic, Parsed, Span, Symbol, SyntaxKind, SyntaxNode, TokenKind, lex};

mod declarations;
mod expressions;
mod types;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body {
    File,
    Module,
    TemplateModule,
    Fields,
    Union,
    Interface,
    Value,
    Annotation,
    Bitset,
    Component,
    PortType,
    Connector,
    Home,
}

#[derive(Clone, Copy)]
struct Mark {
    token: usize,
    children: usize,
}

struct Parser<'a> {
    source: &'a str,
    parsed: Parsed,
    pos: usize,
    scope: Vec<String>,
    /// Completed nodes awaiting their parent.
    pending: Vec<usize>,
    depth: usize,
}

pub fn parse(source: &str) -> Parsed {
    let (tokens, diagnostics) = lex(source);
    let mut parser = Parser {
        source,
        parsed: Parsed {
            tokens,
            diagnostics,
            ..Parsed::default()
        },
        pos: 0,
        scope: vec![],
        pending: vec![],
        depth: 0,
    };
    parser.body(Body::File);
    parser.parsed.roots = parser.pending;
    parser.parsed
}

impl<'a> Parser<'a> {
    fn span(&self) -> Span {
        self.parsed.tokens.get(self.pos).map_or(
            Span {
                start: self.source.len(),
                end: self.source.len(),
            },
            |t| t.span,
        )
    }

    fn text(&self, ahead: usize) -> &'a str {
        self.parsed
            .tokens
            .get(self.pos + ahead)
            .map_or("", |t| &self.source[t.span.start..t.span.end])
    }

    fn kind(&self) -> Option<TokenKind> {
        self.parsed.tokens.get(self.pos).map(|t| t.kind)
    }

    fn at(&self, text: &str) -> bool {
        self.text(0) == text
    }

    fn eat(&mut self, text: &str) -> bool {
        if self.at(text) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, text: &str) -> bool {
        if self.eat(text) {
            true
        } else {
            self.error(format!("expected `{text}`"));
            false
        }
    }

    fn error(&mut self, message: impl Into<String>) {
        self.parsed.diagnostics.push(Diagnostic {
            message: message.into(),
            span: self.span(),
        });
    }

    fn mark(&self) -> Mark {
        Mark {
            token: self.pos,
            children: self.pending.len(),
        }
    }

    fn end(&self) -> usize {
        self.pos
            .checked_sub(1)
            .map_or(0, |i| self.parsed.tokens[i].span.end)
    }

    fn finish(&mut self, mark: Mark, kind: SyntaxKind) {
        let start = self
            .parsed
            .tokens
            .get(mark.token)
            .map_or(self.source.len(), |t| t.span.start);
        let children = self.pending.split_off(mark.children);
        // A missing child may precede an unconsumed token beyond intervening trivia.
        let child_end = children
            .last()
            .map_or(start, |&i| self.parsed.syntax[i].span.end);
        let span = Span {
            start,
            end: self.end().max(child_end),
        };
        self.pending.push(self.parsed.syntax.len());
        self.parsed.syntax.push(SyntaxNode {
            kind,
            span,
            children,
        });
    }

    // Bound recursive input on native and small WebAssembly stacks. The caller's normal
    // synchronization then resumes at the next semicolon or enclosing brace.
    fn enter(&mut self) -> bool {
        if self.depth == 64 {
            self.error("syntax nesting limit exceeded");
            self.recover();
            return false;
        }
        self.depth += 1;
        true
    }

    fn recover(&mut self) {
        let mark = self.mark();
        while self.kind().is_some() && !matches!(self.text(0), ";" | "}") {
            self.pos += 1;
            if Self::declaration_start(self.text(0)) {
                break;
            }
        }
        if self.pos != mark.token {
            self.finish(mark, SyntaxKind::Error);
        }
    }

    fn identifier(&mut self) -> Option<Span> {
        if self.kind() == Some(TokenKind::Identifier) {
            let span = self.span();
            self.pos += 1;
            Some(span)
        } else {
            self.error("expected identifier");
            None
        }
    }

    fn symbol(&mut self, kind: &str, start: usize, name_span: Span) -> usize {
        let name = &self.source[name_span.start..name_span.end];
        let id = self.parsed.symbols.len();
        self.parsed.symbols.push(Symbol {
            kind: kind.into(),
            name: name.strip_prefix('_').unwrap_or(name).into(),
            span: Span {
                start,
                end: name_span.end,
            },
            scope: self.scope.clone(),
            name_span,
            forward: false,
            body_span: None,
            bases: vec![],
        });
        id
    }

    fn named(&mut self, kind: &str, start: usize) -> Option<usize> {
        let name = self.identifier()?;
        Some(self.symbol(kind, start, name))
    }

    fn record_body(&mut self, id: Option<usize>, start: usize) {
        let end = self.span().start;
        if let Some(id) = id {
            self.parsed.symbols[id].body_span = Some(Span { start, end });
        }
    }

    fn close_symbol(&mut self, id: Option<usize>, end: usize) {
        if let Some(id) = id {
            self.parsed.symbols[id].span.end = end;
        }
    }

    fn push_scope(&mut self, id: Option<usize>) {
        if let Some(id) = id {
            self.scope.push(self.parsed.symbols[id].name.clone());
        }
    }

    fn pop_scope(&mut self, id: Option<usize>) {
        if id.is_some() {
            self.scope.pop();
        }
    }

    fn scoped_name(&mut self) -> Option<Span> {
        let mark = self.mark();
        self.eat("::");
        let mut name = self.identifier();
        while self.eat("::") {
            name = self.identifier();
        }
        self.finish(mark, SyntaxKind::ScopedName);
        name
    }

    fn name_list(&mut self) {
        self.scoped_name();
        while self.eat(",") {
            self.scoped_name();
        }
    }

    fn annotations(&mut self) {
        while self.at("@") && self.text(1) != "annotation" {
            let mark = self.mark();
            self.pos += 1;
            self.scoped_name();
            if self.eat("(") {
                loop {
                    if self.kind() == Some(TokenKind::Identifier) && self.text(1) == "=" {
                        self.pos += 2;
                    }
                    self.expression(false);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")");
            }
            self.finish(mark, SyntaxKind::Annotation);
        }
    }
}
