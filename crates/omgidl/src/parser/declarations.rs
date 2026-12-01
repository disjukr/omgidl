use super::types::TypeUse;
use super::*;

impl Parser<'_> {
    pub(super) fn declaration_start(word: &str) -> bool {
        matches!(
            word,
            "module"
                | "struct"
                | "union"
                | "interface"
                | "const"
                | "typedef"
                | "enum"
                | "exception"
                | "native"
                | "valuetype"
                | "eventtype"
                | "component"
                | "porttype"
                | "connector"
                | "home"
                | "abstract"
                | "custom"
                | "local"
                | "bitmask"
                | "bitset"
                | "import"
                | "typeid"
                | "typeprefix"
                | "alias"
        )
    }

    pub(super) fn body(&mut self, body: Body) {
        if !self.enter() {
            return;
        }
        while self.kind().is_some() {
            if self.at("}") && body != Body::File {
                break;
            }
            // A declaration cannot be a struct field or a union branch. Leave it
            // for the enclosing module when a closing brace was omitted.
            if matches!(body, Body::Fields | Body::Union | Body::Bitset)
                && Self::declaration_start(self.text(0))
                && !(body == Body::Fields && self.inline_member_type())
            {
                break;
            }
            let mark = self.mark();
            let start = self.span().start;
            self.annotations();
            let symbol = self.declaration(body, start);
            if self.pos == mark.token && !self.at(";") {
                if self.at("}") {
                    self.pos += 1;
                } else {
                    self.recover();
                }
            }
            self.expect(";");
            if let Some(id) = symbol {
                let end = self.end().max(self.parsed.symbols[id].span.end);
                self.close_symbol(symbol, end);
            }
            self.finish(mark, SyntaxKind::Declaration);
        }
        self.depth -= 1;
    }

    fn declaration(&mut self, body: Body, start: usize) -> Option<usize> {
        if matches!(body, Body::Fields | Body::Union | Body::Bitset) {
            self.data_member(body, start);
            return None;
        }

        let word = self.text(0);
        if Self::declaration_start(word) || (word == "@" && self.text(1) == "annotation") {
            let allowed = match body {
                Body::File | Body::Module => word != "alias",
                Body::TemplateModule => true,
                Body::Interface | Body::Home | Body::Value => matches!(
                    word,
                    "const"
                        | "exception"
                        | "native"
                        | "typedef"
                        | "struct"
                        | "union"
                        | "enum"
                        | "bitset"
                        | "bitmask"
                        | "typeid"
                        | "typeprefix"
                        | "import"
                ),
                Body::Annotation => matches!(word, "const" | "enum" | "typedef"),
                _ => false,
            };
            if !allowed {
                self.error(format!("`{word}` declaration is not allowed in this scope"));
            }
        }
        let modifier = self.text(0);
        if matches!(modifier, "abstract" | "local" | "custom") {
            self.pos += 1;
            if !matches!(
                (modifier, self.text(0)),
                ("abstract" | "local", "interface")
                    | ("abstract" | "custom", "valuetype" | "eventtype")
            ) {
                self.error("invalid declaration modifier");
            }
        }

        match self.text(0) {
            "module" | "alias" => return self.module(start),
            "struct" | "exception" | "union" | "interface" | "valuetype" | "eventtype" | "home"
            | "component" | "porttype" | "connector" | "bitset" | "enum" | "bitmask" => {
                return self.container(start, false);
            }
            "@" if self.text(1) == "annotation" => return self.container(start, false),
            "typedef" => {
                self.pos += 1;
                if matches!(
                    self.text(0),
                    "struct" | "enum" | "union" | "bitset" | "bitmask"
                ) {
                    let type_start = self.span().start;
                    self.container(type_start, true);
                } else {
                    self.type_spec();
                }
                self.declarators("typedef", start, true);
            }
            "const" => {
                self.pos += 1;
                self.type_for(TypeUse::Constant);
                let symbol = self.named("const", start);
                self.expect("=");
                self.expression(false);
                return symbol;
            }
            "native" => {
                self.pos += 1;
                return self.named("native", start);
            }
            "import" => {
                self.pos += 1;
                if self.kind() == Some(TokenKind::String) {
                    self.strings();
                } else {
                    self.scoped_name();
                }
            }
            "typeid" | "typeprefix" => {
                self.pos += 1;
                self.scoped_name();
                self.strings();
            }
            "attribute" | "readonly"
                if matches!(
                    body,
                    Body::Interface
                        | Body::Value
                        | Body::Home
                        | Body::Component
                        | Body::PortType
                        | Body::Connector
                ) =>
            {
                let readonly = self.eat("readonly");
                self.expect("attribute");
                self.type_spec();
                self.declarator("attribute", start, false);
                if self.eat(",") {
                    self.declarators("attribute", self.span().start, false);
                } else if readonly {
                    self.raises("raises");
                } else {
                    self.raises("getraises");
                    self.raises("setraises");
                }
            }
            "finder" if body == Body::Home => {
                self.pos += 1;
                return self.operation("finder", start, true);
            }
            "factory" if matches!(body, Body::Value | Body::Home) => {
                let kind = self.text(0);
                self.pos += 1;
                return self.operation(kind, start, true);
            }
            "provides" | "uses" | "emits" | "publishes" | "consumes" | "port" | "mirrorport"
                if matches!(body, Body::Component | Body::Connector | Body::PortType) =>
            {
                let kind = self.text(0);
                self.pos += 1;
                if body != Body::Component && matches!(kind, "emits" | "publishes" | "consumes") {
                    self.error(format!("`{kind}` is only allowed in a component"));
                }
                if kind == "uses" {
                    self.eat("multiple");
                }
                if matches!(kind, "provides" | "uses") && self.eat("Object") {
                    return self.named(kind, start);
                }
                self.scoped_name();
                return self.named(kind, start);
            }
            "public" | "private" if body == Body::Value => {
                self.pos += 1;
                self.type_spec();
                self.declarators("field", start, true);
            }
            _ if body == Body::Annotation && self.type_start() => {
                self.type_for(TypeUse::Annotation);
                let symbol = self.declarator("field", start, false);
                if self.eat("default") {
                    self.expression(false);
                }
                return symbol;
            }
            _ if matches!(body, Body::Interface | Body::Home | Body::Value)
                && (self.type_start() || matches!(self.text(0), "oneway" | "void")) =>
            {
                let oneway = self.eat("oneway");
                if oneway {
                    self.expect("void");
                } else if !self.eat("void") {
                    self.type_spec();
                }
                return self.operation("operation", start, oneway);
            }
            _ => {
                self.error("expected declaration");
                self.recover();
            }
        }
        None
    }

    fn container(&mut self, start: usize, inline: bool) -> Option<usize> {
        let abstract_value = self
            .pos
            .checked_sub(1)
            .and_then(|i| self.parsed.tokens.get(i))
            .is_some_and(|t| &self.source[t.span.start..t.span.end] == "abstract");
        self.eat("@");
        let kind = self.text(0);
        self.pos += 1;
        let symbol = self.named(kind, start);
        if (self.at(";") || (inline && self.kind() == Some(TokenKind::Identifier)))
            && matches!(
                kind,
                "struct"
                    | "union"
                    | "interface"
                    | "valuetype"
                    | "eventtype"
                    | "component"
                    | "porttype"
            )
        {
            if let Some(id) = symbol {
                self.parsed.symbols[id].forward = true;
            }
            return symbol;
        }
        if kind == "valuetype" && self.type_start() {
            self.type_spec();
            return symbol;
        }
        if self.eat(":") {
            match kind {
                "valuetype" | "eventtype" => {
                    self.eat("truncatable");
                    self.bases(symbol, true);
                }
                "interface" => self.bases(symbol, true),
                "struct" | "bitset" | "home" | "component" | "connector" => {
                    self.bases(symbol, false)
                }
                _ => {
                    self.error(format!("`{kind}` does not allow inheritance"));
                    self.name_list();
                }
            }
        }
        if self.eat("supports") {
            if matches!(kind, "valuetype" | "eventtype" | "home" | "component") {
                self.bases(symbol, true);
            } else {
                self.error(format!("`{kind}` does not allow a supports clause"));
                self.name_list();
            }
        }
        if kind == "home" {
            self.expect("manages");
            self.scoped_name();
            if self.eat("primarykey") {
                self.scoped_name();
            }
        }
        let mut body_start = None;
        if kind == "union" {
            self.expect("switch");
            if self.expect("(") {
                body_start = Some(self.end());
            }
            self.type_for(TypeUse::Discriminator);
            self.expect(")");
        }
        if !self.expect("{") {
            return symbol;
        }
        if matches!(kind, "enum" | "bitmask") {
            self.enum_body(kind);
        } else {
            let body = match kind {
                "struct" | "exception" => Body::Fields,
                "union" => Body::Union,
                "bitset" => Body::Bitset,
                "annotation" => Body::Annotation,
                "home" => Body::Home,
                "valuetype" | "eventtype" if abstract_value => Body::Interface,
                "valuetype" | "eventtype" => Body::Value,
                "component" => Body::Component,
                "porttype" => Body::PortType,
                "connector" => Body::Connector,
                _ => Body::Interface,
            };
            if matches!(body, Body::Connector | Body::Union | Body::PortType) && self.at("}") {
                self.error(format!("`{kind}` body requires at least one member"));
            }
            if body == Body::PortType && matches!(self.text(0), "attribute" | "readonly") {
                self.error("a porttype body must start with a port reference");
            }
            let start = body_start.unwrap_or_else(|| self.end());
            self.push_scope(symbol);
            self.body(body);
            self.record_body(symbol, start);
            self.pop_scope(symbol);
        }
        let closed = self.expect("}");
        let end = if !closed && self.kind().is_none() {
            self.source.len()
        } else {
            self.end()
        };
        self.close_symbol(symbol, end);
        symbol
    }

    fn bases(&mut self, symbol: Option<usize>, multiple: bool) {
        loop {
            let start = self.span().start;
            let name = self.scoped_name();
            if let (Some(id), Some(last)) = (symbol, name) {
                self.parsed.symbols[id].bases.push(Span {
                    start,
                    end: last.end,
                });
            }
            if !multiple || !self.eat(",") {
                break;
            }
        }
    }

    fn enum_body(&mut self, kind: &str) {
        let kind = if kind == "enum" {
            "enumerator"
        } else {
            "bitValue"
        };
        loop {
            let mark = self.mark();
            let start = self.span().start;
            self.annotations();
            self.named(kind, start);
            self.finish(mark, SyntaxKind::Declarator);
            if self.eat(",") {
                continue;
            }
            if self.kind() == Some(TokenKind::Identifier) {
                self.error("expected `,` between enumerators");
                continue;
            }
            break;
        }
    }

    // Some IDL sources use inline constructed member types (see §7.5).
    // A declarator after the closing brace distinguishes these from a sibling
    // declaration following a missing closing brace.
    fn inline_member_type(&self) -> bool {
        if !matches!(
            self.text(0),
            "struct" | "enum" | "union" | "bitset" | "bitmask"
        ) {
            return false;
        }
        let mut depth = 0usize;
        for (i, token) in self.parsed.tokens[self.pos + 1..].iter().enumerate() {
            match &self.source[token.span.start..token.span.end] {
                "{" => depth += 1,
                "}" if depth == 0 => break,
                "}" => {
                    depth -= 1;
                    if depth == 0 {
                        let next = self.pos + i + 2;
                        return self
                            .parsed
                            .tokens
                            .get(next)
                            .is_some_and(|t| t.kind == TokenKind::Identifier)
                            || self.text(i + 2) == "@";
                    }
                }
                ";" if depth == 0 => break,
                _ => {}
            }
        }
        false
    }

    fn data_member(&mut self, body: Body, start: usize) {
        if body == Body::Bitset {
            if !self.expect("bitfield") {
                self.recover();
                return;
            }
            self.expect("<");
            self.expression(true);
            if self.eat(",") {
                self.type_for(TypeUse::BitfieldDestination);
            }
            self.expect(">");
            while self.kind() == Some(TokenKind::Identifier) {
                self.declarator("bitfield", start, false);
            }
            return;
        }
        if body == Body::Union {
            if !matches!(self.text(0), "case" | "default") {
                self.error("expected case or default label");
            }
            while matches!(self.text(0), "case" | "default") {
                if self.eat("case") {
                    self.expression(false);
                } else {
                    self.pos += 1;
                }
                self.expect(":");
                self.annotations();
            }
        }
        if matches!(
            self.text(0),
            "struct" | "enum" | "union" | "bitset" | "bitmask"
        ) {
            let mark = self.mark();
            self.container(self.span().start, true);
            self.finish(mark, SyntaxKind::Type);
        } else {
            self.type_spec();
        }
        if body == Body::Union {
            self.declarator("field", start, true);
        } else {
            self.declarators("field", start, true);
        }
    }

    fn raises(&mut self, keyword: &str) {
        if self.eat(keyword) {
            self.expect("(");
            self.name_list();
            self.expect(")");
        }
    }

    fn operation(&mut self, kind: &str, start: usize, only_in: bool) -> Option<usize> {
        let symbol = self.named(kind, start);
        let mark = self.mark();
        if self.expect("(") {
            let start = self.end();
            self.push_scope(symbol);
            if !self.at(")") {
                loop {
                    let start = self.span().start;
                    self.annotations();
                    if only_in || !matches!(self.text(0), "in" | "out" | "inout") {
                        self.expect("in");
                    } else {
                        self.pos += 1;
                    }
                    self.type_spec();
                    self.declarator("parameter", start, false);
                    if !self.eat(",") {
                        break;
                    }
                }
            }
            self.record_body(symbol, start);
            self.expect(")");
            self.pop_scope(symbol);
        }
        self.finish(mark, SyntaxKind::Parameters);
        if kind != "operation" || !only_in {
            self.raises("raises");
        }
        if kind == "operation" && self.eat("context") {
            self.expect("(");
            self.strings();
            while self.eat(",") {
                self.strings();
            }
            self.expect(")");
        }
        symbol
    }

    fn module(&mut self, start: usize) -> Option<usize> {
        let alias = self.at("alias");
        self.pos += 1;
        let path_start = self.span().start;
        let name = self.scoped_name();
        // Both module definitions and instantiations can begin with M<...>.
        // A body after the arguments distinguishes the formal parameter list.
        let has_body = !alias
            && (!self.at("<")
                || self.parsed.tokens[self.pos..]
                    .iter()
                    .find_map(|t| match &self.source[t.span.start..t.span.end] {
                        "{" => Some(true),
                        ";" | "}" => Some(false),
                        _ => None,
                    })
                    .unwrap_or(false));
        if !has_body {
            self.expect("<");
            loop {
                if alias {
                    self.identifier();
                } else if self.type_start() && self.kind() == Some(TokenKind::Keyword) {
                    self.type_spec();
                } else {
                    self.expression(true);
                }
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(">");
            return self.named("module", start);
        }
        if let Some(last) = name
            && last.start != path_start
        {
            self.parsed.diagnostics.push(Diagnostic {
                message: "module definition requires an unqualified name".into(),
                span: Span {
                    start: path_start,
                    end: last.end,
                },
            });
        }
        let symbol = name.map(|name| self.symbol("module", start, name));
        self.push_scope(symbol);
        let mut parameter_start = None;
        if self.eat("<") {
            parameter_start = Some(self.end());
            loop {
                let start = self.span().start;
                match self.text(0) {
                    "const" => {
                        self.pos += 1;
                        self.type_for(TypeUse::Constant);
                    }
                    "sequence" if self.text(1) == "<" => self.type_spec(),
                    "typename" | "interface" | "valuetype" | "eventtype" | "struct" | "union"
                    | "exception" | "enum" | "sequence" => self.pos += 1,
                    _ => self.error("expected template parameter type"),
                }
                self.declarator("templateParameter", start, false);
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(">");
        }
        if self.expect("{") {
            let start = parameter_start.unwrap_or_else(|| self.end());
            if self.at("}") {
                self.error("module body requires at least one declaration");
            }
            self.body(if parameter_start.is_some() {
                Body::TemplateModule
            } else {
                Body::Module
            });
            self.record_body(symbol, start);
            if !self.expect("}") && self.kind().is_none() {
                self.close_symbol(symbol, self.source.len());
            }
        } else if let Some(start) = parameter_start {
            self.record_body(symbol, start);
        }
        self.pop_scope(symbol);
        symbol
    }
}
