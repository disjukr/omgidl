use omgidl::{KEYWORDS, Parsed, SyntaxKind, TokenKind, lex, parse};

fn valid(source: &str) -> Parsed {
    let parsed = parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    parsed
}

#[test]
fn lexical_boundaries_and_reserved_words() {
    assert!(KEYWORDS.windows(2).all(|w| w[0] < w[1]));
    let source = "/*😀*/_interface :: M // note\r\n L'ø' L\"a\\\"b\" .25E+2 5D 012 0xFA";
    let (tokens, diagnostics) = lex(source);
    assert!(diagnostics.is_empty());
    let text = tokens
        .iter()
        .map(|t| &source[t.span.start..t.span.end])
        .collect::<Vec<_>>();
    assert_eq!(
        text,
        [
            "_interface",
            "::",
            "M",
            "L'ø'",
            "L\"a\\\"b\"",
            ".25E+2",
            "5D",
            "012",
            "0xFA"
        ]
    );
    assert_eq!(tokens[0].kind, TokenKind::Identifier);
    assert_eq!(tokens[1].kind, TokenKind::Scope);
    assert_eq!(lex("Struct 018 /*").1.len(), 3);
}

#[test]
fn parses_data_and_preserves_precise_syntax_and_names() {
    let source = r#"
      // Source prefix 😀
      module Demo {
        @annotation Trace { string label default "a" "b"; };
        const long Limit = 1 + 2 * (3 << 2);
        typedef map<string<16>, sequence<uint32, Limit>> Rows;
        typedef sequence<string<Limit>> Names, OtherNames;
        typedef string<Limit >> 2> Smaller;
        typedef fixed<Limit >> Limit, 1> Decimal;
        @Trace(label = "message")
        struct Record { Rows rows[2][3], extra; unsigned long long _interface; };
        struct Later;
        enum Color { RED, BLUE };
        union Choice switch(Color) { case RED: case BLUE: Record rec; default: long fallback; };
        bitset Mask { bitfield<4, uint8> nibble; bitfield<1>; };
        bitmask Flags { @position(2) warn, trace_enabled };
      };
    "#;
    let tree = valid(source);
    let field = tree.symbols.iter().find(|s| s.name == "interface").unwrap();
    assert_eq!(field.scope, ["Demo", "Record"]);
    assert_eq!(
        &source[field.name_span.start..field.name_span.end],
        "_interface"
    );
    let row = tree.symbols.iter().find(|s| s.name == "rows").unwrap();
    assert_eq!(&source[row.span.start..row.span.end], "Rows rows[2][3]");
    assert!(
        tree.symbols
            .iter()
            .find(|s| s.name == "Later")
            .unwrap()
            .forward
    );
    assert_eq!(
        tree.symbols.iter().find(|s| s.name == "RED").unwrap().scope,
        ["Demo"]
    );
    assert_eq!(tree.roots.len(), 1);
    let rhs = tree
        .syntax
        .iter()
        .find(|n| {
            n.kind == SyntaxKind::BinaryExpression
                && &source[n.span.start..n.span.end] == "1 + 2 * (3 << 2)"
        })
        .unwrap();
    assert_eq!(
        &source[tree.syntax[rhs.children[1]].span.start..tree.syntax[rhs.children[1]].span.end],
        "2 * (3 << 2)"
    );
}

#[test]
fn parses_interfaces_components_and_template_modules() {
    let tree = valid(
        r#"
        module Bag<typename T, const long Bound> {
            typedef sequence<T, Bound> Values;
        };
        module Bag<long, 32> Numbers;
        exception Failure { string reason; };
        abstract interface Base {
            readonly attribute long value raises(Failure);
            oneway void send(in long id);
        };
        local interface API : Base {
            attribute string key getraises(Failure) setraises(Failure);
            Numbers::Values lookup(in string name, out boolean found) raises(Failure);
        };
        custom valuetype Item supports API {
            public long number;
            factory init(in long seed);
        };
        component Service supports API { provides API apiRef; uses multiple Base peers; };
        home Registry manages Service { finder find(in long id); };
    "#,
    );
    let param = tree.symbols.iter().find(|s| s.name == "found").unwrap();
    assert_eq!(param.scope, ["API", "lookup"]);
    assert!(
        tree.symbols
            .iter()
            .any(|s| s.name == "T" && s.scope == ["Bag"])
    );
    assert!(
        tree.symbols
            .iter()
            .any(|s| s.name == "find" && s.kind == "finder")
    );
}

#[test]
fn recovers_without_losing_later_declarations_or_utf8_offsets() {
    let source = "/* 👩‍🚀 */ module App { struct Broken { long ; string kept }\n struct Next { long ok; }; const long N = ; };";
    let parsed = parse(source);
    assert!(!parsed.diagnostics.is_empty());
    for name in ["kept", "Next", "ok", "N"] {
        let s = parsed.symbols.iter().find(|s| s.name == name).unwrap();
        assert_eq!(&source[s.name_span.start..s.name_span.end], name);
    }
    for node in &parsed.syntax {
        assert!(source.get(node.span.start..node.span.end).is_some());
        for &id in &node.children {
            let child = &parsed.syntax[id];
            assert!(node.span.start <= child.span.start && child.span.end <= node.span.end);
        }
    }
    for d in &parsed.diagnostics {
        assert!(source.get(d.span.start..d.span.end).is_some());
    }
    let partial = "module App { struct S { long x;    ";
    assert_eq!(
        parse(partial)
            .symbols
            .iter()
            .find(|s| s.name == "S")
            .unwrap()
            .span
            .end,
        partial.len()
    );
}

#[test]
fn bounded_nesting_and_truncated_literals_recover() {
    let mut text = "const long X = ".to_string();
    text.push_str(&"(".repeat(10000));
    text.push_str("2; struct After {};");
    let result = parse(&text);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.message.contains("nesting"))
    );
    assert!(result.symbols.iter().any(|s| s.name == "After"));
    let parsed = parse("const string Oops = \"unterminated\nstruct Recovered {};");
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|d| d.message == "unterminated literal")
    );
    assert!(parsed.symbols.iter().any(|s| s.name == "Recovered"));
}

#[test]
fn completion_scopes_end_at_the_delimiter_and_remain_open_at_incomplete_eof() {
    use omgidl::analysis::Analysis;
    use omgidl::preprocessor::preprocess;

    fn labels(source: &str, offset: usize) -> Vec<String> {
        Analysis::new(preprocess("a.idl", source, |_, _, _| None))
            .completions("a.idl", offset)
            .into_iter()
            .map(|c| c.label)
            .collect()
    }

    let source = "struct S { long member; };";
    assert!(labels(source, source.find('}').unwrap()).contains(&"member".into()));
    assert!(!labels(source, source.len()).contains(&"member".into()));
    let partial = "struct S { long member;    ";
    assert!(labels(partial, partial.len()).contains(&"member".into()));
    let source = "interface I { void op(in long param) raises(Error); };";
    assert!(labels(source, source.find(')').unwrap()).contains(&"param".into()));
    assert!(!labels(source, source.find("Error").unwrap()).contains(&"param".into()));
    let source = "struct Parent {}; struct Child : Parent { long member; };";
    assert!(!labels(source, source.rfind("Parent").unwrap()).contains(&"member".into()));
}

#[test]
fn inline_constructed_types_and_forward_aliases_keep_their_scopes() {
    let source = r#"
        typedef struct Future FutureAlias;
        typedef struct Pair { short left; short right; } Pairs[4];
        struct Outer {
            struct Nested { long x; } item;
            enum State { idle, running } state;
        };
        struct Future { Outer data; };
    "#;
    let tree = valid(source);
    let symbol = |name: &str| tree.symbols.iter().find(|s| s.name == name).unwrap();
    assert!(symbol("Future").forward);
    assert_eq!(symbol("Nested").scope, ["Outer"]);
    assert_eq!(symbol("x").scope, ["Outer", "Nested"]);
    assert_eq!(symbol("item").scope, ["Outer"]);
    assert_eq!(symbol("Pairs").scope.len(), 0);
}

#[test]
fn declaration_placement_and_restricted_type_diagnostics() {
    for bad in [
        "interface I { module M { const long N = 1; }; };",
        "component C { struct Nested {}; };",
        "valuetype V { finder find(); };",
        "porttype P { emits Event e; };",
        "@annotation A { interface I; };",
        "struct S : A, B {};",
        "union U switch(string) { default: long n; };",
        "bitset B { bitfield<1, string> bad; };",
        "const map<long, long> Bad = 1;",
        "struct S { fixed bad; };",
        "interface I { oneway void op() raises(E); };",
    ] {
        assert!(
            !parse(bad).diagnostics.is_empty(),
            "missing diagnostic for {bad}"
        );
    }
    valid(
        r#"module Traits<typename T> { alias Traits<T> AlsoTraits; };
        valuetype Boxed long;
        typedef fixed<8,2> Price;
        const fixed Total = 1.00D;"#,
    );
}

#[test]
fn numeric_and_escape_diagnostics_distinguish_wide_literals() {
    let valid = r#"'\0' L'\u3bc' "\xff" "\12" L"\u0041" 'ø' 12. .5D 1E-3 0XFE"#;
    assert!(lex(valid).1.is_empty());
    assert!(lex(r#""""#).1.is_empty());
    for bad in [
        r#"''"#,
        r#""\u1234""#,
        r#""\0""#,
        r#""\x""#,
        r#"'\q'"#,
        "0x",
        "1e+",
        "0xFU",
        "018",
    ] {
        assert_eq!(lex(bad).1.len(), 1, "missing literal diagnostic for {bad}");
    }
}
