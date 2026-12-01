use super::*;

fn standalone(text: &str) -> Preprocessed {
    preprocess("main.idl", text, |_, _, _| None)
}

#[test]
fn conditionals_use_macro_values_precedence_and_short_circuiting() {
    let result = standalone(
        r#"
#define FLAG 0x3
#if !defined(FLAG) || (FLAG << 1) != 6 || -1 < 3U || (1 ? -1 : 1u) < 3 || 0xFFFFFFFFFFFFFFFFu / 3 != 0x5555555555555555u
#error wrong branch
#elif FLAG + 3 * 2 == 9 && (0 ? 1 / 0 : 1) && (1 || 1 / 0)
module Active {};
#else
#error wrong alternative
#endif
#undef FLAG
#ifdef FLAG
#include "unused.idl"
#endif
"#,
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.text.contains("module Active"));
    assert!(!result.text.contains("wrong"));
    assert!(result.includes.is_empty());
}

#[test]
fn includes_share_macros_and_preserve_utf8_locations() {
    let main = "// 🍐\r\n#define HEADER <types.idl>\r\n#include HEADER\r\nVALUE After;";
    let header = "#define VALUE long\nstruct Pêche { VALUE field; };";
    let result = preprocess("main.idl", main, |file, path, angle| {
        assert_eq!((file, path, angle), ("main.idl", "types.idl", true));
        Some(("types.idl".into(), header.into()))
    });
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.text.contains("long After;"));
    let virtual_name = result.text.find("Pêche").unwrap();
    let physical_name = header.find("Pêche").unwrap();
    let loc = result.location(virtual_name, virtual_name + "Pêche".len());
    assert_eq!(
        (loc.file.as_str(), loc.start, loc.end),
        ("types.idl", physical_name, physical_name + "Pêche".len())
    );
    assert_eq!(
        result.offsets("types.idl", physical_name + 1),
        [virtual_name + 1]
    );
    let macro_use = result.text.rfind("long").unwrap();
    let physical_use = main.rfind("VALUE").unwrap();
    assert_eq!(
        result.location(macro_use, macro_use + 4),
        Location {
            file: "main.idl".into(),
            start: physical_use,
            end: physical_use + 5
        }
    );
    let include = &result.includes[0];
    assert_eq!(
        &main[include.location.start..include.location.end],
        "HEADER"
    );
    assert_eq!(
        result.offsets("main.idl", main.len()).last(),
        Some(&result.text.len())
    );
}

#[test]
fn guards_and_pragma_once_allow_recursion_and_repeat_includes() {
    let a = "#ifndef A\n#define A\n#include \"b.idl\"\nstruct AType {};\n#endif\n";
    let b = "#pragma once\n#include \"a.idl\"\nstruct BType {};\n";
    let result = preprocess(
        "root",
        "#include \"a.idl\"\n#include \"b.idl\"\n",
        |_, path, _| Some((path.into(), if path == "a.idl" { a } else { b }.into())),
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(result.text.matches("AType").count(), 1);
    assert_eq!(result.text.matches("BType").count(), 1);
    assert_eq!(result.pragmas.len(), 1);
}

#[test]
fn splices_before_tokenization_and_preserves_name_spans() {
    let source = "#def\\\r\nine TYPE lo\\\nng\nTYPE na\\\nme;";
    let result = standalone(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.text.contains("long name;"));
    let name = result.text.find("name").unwrap();
    let loc = result.location(name, name + 4);
    assert_eq!(&source[loc.start..loc.end], "na\\\nme");
    let loc = result.location(name + 2, name + 4);
    assert_eq!(&source[loc.start..loc.end], "me");
}

#[test]
fn expands_functions_stringification_paste_and_aliases() {
    let source = r#"
#define CAT(a,b) a ## b
#define STR(x) # x
#define WRAP(x) struct x { long field; };
#define DECL WRAP
DECL(CAT(Node,ID))
const string text = STR("x" /* comment */  y);
#define RECURSE RECURSE
RECURSE
"#;
    let result = standalone(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.text.contains("struct NodeID"), "{}", result.text);
    assert!(result.text.contains(r#""\"x\" y""#), "{}", result.text);
    assert!(result.text.ends_with("RECURSE\n"));
}

#[test]
fn macro_argument_definition_points_at_argument() {
    let source = "#define DECL(name) struct name {};\nDECL(\n  Particle\n)";
    let result = standalone(source);
    let at = result.text.find("Particle").unwrap();
    let loc = result.location(at, at + 8);
    assert_eq!(&source[loc.start..loc.end], "Particle");
    assert_eq!(result.offsets("main.idl", loc.start + 1)[0], at + 1);
}

#[test]
fn ignores_directives_in_comments_and_preserves_quoted_text() {
    let source = "/*\n#define X 1\n*/\n#ifndef X\nconst string s = \"#define X//abc\";\n#endif\n";
    let result = standalone(source);
    assert!(result.diagnostics.is_empty());
    assert!(result.text.contains("\"#define X//abc\""));
}

#[test]
fn line_numbers_do_not_change_editor_coordinates() {
    let source = "#line 14 \"mapped.idl\"\n# define N __LINE__\nconst long line = N;\nconst string name = __FILE__;\n";
    let result = standalone(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let at = result.text.find("15").unwrap();
    assert_eq!(
        result.location(at, at + 2),
        Location {
            file: "main.idl".into(),
            start: source.find("N;").unwrap(),
            end: source.find("N;").unwrap() + 1
        }
    );
    assert!(result.text.contains("\"mapped.idl\""));
}

#[test]
fn malformed_directives_and_recursive_include_report_and_resume() {
    let source =
        "#endif\n#if (1\n#else\n#include \"cycle\"\n#include \"missing\"\nstruct Next {};\n";
    let result = preprocess("main.idl", source, |_, path, _| {
        (path == "cycle").then(|| ("cycle".into(), "#include \"cycle\"\n".into()))
    });
    assert_eq!(result.diagnostics.len(), 5, "{:?}", result.diagnostics);
    assert!(result.text.contains("struct Next"));
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.location.file == "cycle")
    );
    assert_eq!(standalone("").offsets("main.idl", 0), [0]);
}

#[test]
fn async_includes_suspend_once_each_and_share_macro_state() {
    use std::{cell::RefCell, future::poll_fn};

    let reads = RefCell::new(Vec::new());
    let source = "#include <setup>\n#if FLAG\n#include NEXT\n#endif\n";
    let job = preprocess_async("main", source, |from, path, _| {
        reads
            .borrow_mut()
            .push((from.to_string(), path.to_string()));
        let content = match path {
            "setup" => "#define FLAG 1\n#define NEXT \"types\"\n",
            "types" => "#include <values>\n",
            "values" => "module Active {};\n",
            _ => panic!("unexpected include {path}"),
        };
        let mut value = Some((path.to_string(), content.to_string()));
        let mut loading = true;
        poll_fn(move |cx| {
            if std::mem::take(&mut loading) {
                cx.waker().wake_by_ref();
                Poll::Pending
            } else {
                Poll::Ready(Ok::<_, Infallible>(value.take()))
            }
        })
    });
    let mut job = pin!(job);
    let mut cx = Context::from_waker(Waker::noop());
    for (i, (from, path)) in [("main", "setup"), ("main", "types"), ("types", "values")]
        .into_iter()
        .enumerate()
    {
        assert!(job.as_mut().poll(&mut cx).is_pending());
        assert_eq!(reads.borrow().len(), i + 1);
        assert_eq!(reads.borrow()[i], (from.into(), path.into()));
    }
    let Poll::Ready(Ok(output)) = job.poll(&mut cx) else {
        panic!("translation did not complete")
    };
    assert!(output.text.contains("module Active"));
    assert!(output.diagnostics.is_empty());
}

#[test]
fn async_resolver_error_stops_translation_immediately() {
    let mut requested = Vec::new();
    let job = preprocess_async("main", "#include <a>\n#include <b>\n", |_, path, _| {
        requested.push(path.to_string());
        ready(Err("filesystem disconnected"))
    });
    assert!(matches!(
        pin!(job).poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(Err("filesystem disconnected"))
    ));
    assert_eq!(requested, ["a"]);
}
