use super::*;

impl Parser<'_> {
    pub(super) fn expression(&mut self, bound: bool) {
        self.binary(1, bound);
    }

    fn binary(&mut self, min: u8, bound: bool) {
        if !self.enter() {
            return;
        }
        let mark = self.mark();
        self.primary();
        loop {
            let (precedence, count) = match self.text(0) {
                "|" => (1, 1),
                "^" => (2, 1),
                "&" => (3, 1),
                "<" | ">" if self.shift_operator(bound) => (4, 2),
                "+" | "-" => (5, 1),
                "*" | "/" | "%" => (6, 1),
                _ => break,
            };
            if precedence < min {
                break;
            }
            self.pos += count;
            self.binary(precedence + 1, bound);
            self.finish(mark, SyntaxKind::BinaryExpression);
        }
        self.depth -= 1;
    }

    // Angle brackets are individual tokens so nested template types may end in
    // ">>". In a template bound, a shift must still have a right operand.
    fn shift_operator(&self, bound: bool) -> bool {
        if self.text(1) != self.text(0)
            || self.parsed.tokens[self.pos].span.end != self.parsed.tokens[self.pos + 1].span.start
        {
            return false;
        }
        if !bound || self.at("<") {
            return true;
        }
        let rhs = self.parsed.tokens.get(self.pos + 2);
        if rhs.is_some_and(|t| matches!(t.kind, TokenKind::Identifier | TokenKind::Scope)) {
            // Distinguish a named operand ("limit >> shift>") from a declarator
            // after two closers ("sequence<string<limit>> name;").
            let mut after_name = if self.text(2) == "::" { 4 } else { 3 };
            while self.text(after_name) == "::" {
                after_name += 2;
            }
            return matches!(
                self.text(after_name),
                ">" | "<" | "+" | "-" | "*" | "/" | "%" | "&" | "^" | "|"
            ) || (self.text(after_name) == ","
                && self.parsed.tokens[self.pos + after_name + 1..]
                    .iter()
                    .take_while(|t| {
                        !matches!(&self.source[t.span.start..t.span.end], ";" | "}" | "{")
                    })
                    .any(|t| &self.source[t.span.start..t.span.end] == ">"));
        }
        rhs.is_some_and(|t| {
            matches!(
                t.kind,
                TokenKind::Number | TokenKind::Character | TokenKind::String
            )
        }) || matches!(self.text(2), "-" | "+" | "~" | "(" | "FALSE" | "TRUE")
    }

    fn primary(&mut self) {
        let mark = self.mark();
        if matches!(self.text(0), "-" | "+" | "~") {
            self.pos += 1;
            self.operand();
            self.finish(mark, SyntaxKind::UnaryExpression);
        } else {
            self.operand();
        }
    }

    fn operand(&mut self) {
        let mark = self.mark();
        if self.eat("(") {
            self.expression(false);
            self.expect(")");
            self.finish(mark, SyntaxKind::ParenthesizedExpression);
        } else if matches!(self.kind(), Some(TokenKind::Identifier | TokenKind::Scope)) {
            self.scoped_name();
        } else if self.kind() == Some(TokenKind::String) {
            self.strings();
            self.finish(mark, SyntaxKind::Literal);
        } else if matches!(self.kind(), Some(TokenKind::Number | TokenKind::Character))
            || matches!(self.text(0), "TRUE" | "FALSE")
        {
            self.pos += 1;
            self.finish(mark, SyntaxKind::Literal);
        } else if self.kind() == Some(TokenKind::Invalid) {
            self.pos += 1;
            self.finish(mark, SyntaxKind::Error);
        } else {
            self.error("expected constant expression");
            self.finish(mark, SyntaxKind::Error);
        }
    }

    pub(super) fn strings(&mut self) {
        if self.kind() != Some(TokenKind::String) {
            self.error("expected string literal");
        }
        while self.kind() == Some(TokenKind::String) {
            self.pos += 1;
        }
    }
}
