use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TypeUse {
    General,
    Constant,
    Annotation,
    Discriminator,
    BitfieldDestination,
}

impl Parser<'_> {
    pub(super) fn type_start(&self) -> bool {
        matches!(self.kind(), Some(TokenKind::Identifier | TokenKind::Scope))
            || matches!(
                self.text(0),
                "any"
                    | "boolean"
                    | "char"
                    | "wchar"
                    | "double"
                    | "float"
                    | "octet"
                    | "Object"
                    | "ValueBase"
                    | "int8"
                    | "int16"
                    | "int32"
                    | "int64"
                    | "uint8"
                    | "uint16"
                    | "uint32"
                    | "uint64"
                    | "short"
                    | "long"
                    | "unsigned"
                    | "string"
                    | "wstring"
                    | "sequence"
                    | "map"
                    | "fixed"
            )
    }

    pub(super) fn type_spec(&mut self) {
        self.type_for(TypeUse::General);
    }

    pub(super) fn type_for(&mut self, context: TypeUse) {
        if !self.enter() {
            return;
        }
        let mark = self.mark();
        self.annotations();
        let word = self.text(0);
        let integer = matches!(
            word,
            "short"
                | "long"
                | "unsigned"
                | "uint8"
                | "uint16"
                | "uint32"
                | "uint64"
                | "int8"
                | "int16"
                | "int32"
                | "int64"
        ) && self.text(1) != "double";
        let named = matches!(self.kind(), Some(TokenKind::Identifier | TokenKind::Scope));
        let permitted = match context {
            TypeUse::General => true,
            TypeUse::BitfieldDestination => integer || matches!(word, "boolean" | "octet"),
            TypeUse::Discriminator => {
                integer || named || matches!(word, "char" | "wchar" | "boolean" | "octet")
            }
            TypeUse::Annotation | TypeUse::Constant => {
                (context == TypeUse::Annotation && word == "any")
                    || !matches!(word, "any" | "Object" | "ValueBase" | "sequence" | "map")
            }
        };
        if !permitted {
            self.error(format!("type `{word}` is not valid here"));
        }
        match word {
            "unsigned" => {
                self.pos += 1;
                if self.eat("long") {
                    self.eat("long");
                } else {
                    self.expect("short");
                }
            }
            "long" => {
                self.pos += 1;
                if !self.eat("double") {
                    self.eat("long");
                }
            }
            "sequence" | "map" => {
                let map = self.at("map");
                self.pos += 1;
                if self.expect("<") {
                    self.type_spec();
                    if map {
                        self.expect(",");
                        self.type_spec();
                    }
                    if self.eat(",") {
                        self.expression(true);
                    }
                    self.expect(">");
                }
            }
            "string" | "wstring" | "fixed" => {
                let fixed = self.at("fixed");
                self.pos += 1;
                if self.eat("<") {
                    if fixed && matches!(context, TypeUse::Constant | TypeUse::Annotation) {
                        self.error("a fixed constant type does not take bounds");
                    }
                    self.expression(true);
                    if fixed {
                        self.expect(",");
                        self.expression(true);
                    }
                    self.expect(">");
                } else if fixed && context == TypeUse::General {
                    self.error("expected digits and scale for a fixed type");
                }
            }
            _ if matches!(self.kind(), Some(TokenKind::Identifier | TokenKind::Scope)) => {
                self.scoped_name();
            }
            _ if self.type_start() => {
                self.pos += 1;
            }
            _ => self.error("expected type"),
        }
        self.finish(mark, SyntaxKind::Type);
        self.depth -= 1;
    }

    pub(super) fn declarator(&mut self, kind: &str, start: usize, arrays: bool) -> Option<usize> {
        let mark = self.mark();
        self.annotations();
        let symbol = self.named(kind, start);
        if arrays {
            while self.eat("[") {
                self.expression(false);
                self.expect("]");
            }
        }
        self.close_symbol(symbol, self.end());
        self.finish(mark, SyntaxKind::Declarator);
        symbol
    }

    pub(super) fn declarators(&mut self, kind: &str, start: usize, arrays: bool) {
        self.declarator(kind, start, arrays);
        while self.eat(",") {
            let start = self.span().start;
            self.declarator(kind, start, arrays);
        }
    }
}
