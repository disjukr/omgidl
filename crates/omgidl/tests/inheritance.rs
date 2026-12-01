use omgidl::analysis::Analysis;
use omgidl::preprocessor::preprocess;

fn analyze(source: &str) -> Analysis {
    Analysis::new(preprocess("main", source, |_, _, _| None))
}

fn target(analysis: &Analysis, source: &str, occurrence: &str) -> Option<usize> {
    let at = source.find(occurrence).unwrap();
    analysis.definition("main", at).map(|l| l.start)
}

fn labels(analysis: &Analysis, source: &str, before: &str) -> Vec<String> {
    let at = source.find(before).unwrap() + before.len();
    analysis
        .completions("main", at)
        .into_iter()
        .map(|c| c.label)
        .collect()
}

#[test]
fn transitive_inheritance_finds_original_declarations_in_included_files() {
    let base = "module X { interface _module { typedef short Number; }; };";
    let source = r#"#include <base>
module Y {
    interface Middle : ::X /* gap */ :: _module {};
    interface Last : Middle {
        Number adjust(in Number value);
    };
};
typedef Y::Last::Number Result;
"#;
    let analysis = Analysis::new(preprocess("main", source, |_, _, _| {
        Some(("base".into(), base.into()))
    }));
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
    for use_site in ["Number adjust", "Number value", "Number Result"] {
        let decl = analysis
            .definition("main", source.find(use_site).unwrap())
            .unwrap();
        assert_eq!(
            (decl.file.as_str(), decl.start),
            ("base", base.find("Number").unwrap())
        );
    }
    assert_eq!(
        labels(&analysis, source, "typedef Y::Last::"),
        ["Number", "adjust"]
    );
    assert!(labels(&analysis, source, "in ").contains(&"Number".into()));
}

#[test]
fn ambiguity_hides_outer_names_and_qualification_disambiguates() {
    let source = r#"
typedef long Width;
interface A { typedef long Width; };
interface B { typedef short Width; };
interface C : A, B {
    typedef Width Unknown;
    typedef A::Width Chosen;
};
typedef C::Width Other;
"#;
    let a = analyze(source);
    assert_eq!(target(&a, source, "Width Unknown"), None);
    assert_eq!(target(&a, source, "Width Other"), None);
    assert_eq!(
        target(&a, source, "Width Chosen"),
        Some(source.find("long Width; };").unwrap() + 5)
    );
    assert!(!labels(&a, source, "typedef C::").contains(&"Width".into()));
    assert!(!labels(&a, source, "interface C : A, B {\n    typedef ").contains(&"Width".into()));
}

#[test]
fn shared_diamond_is_unique_and_local_members_shadow_each_branch() {
    let source = r#"
interface Origin;
interface Origin { typedef long Item; typedef long Before; };
interface Left : Origin {};
interface Right : Origin {};
interface End : Left, Right { typedef string Before; };
typedef End::Item FromAncestor;
typedef End::Before FromLocal;
"#;
    let a = analyze(source);
    assert!(a.diagnostics().is_empty(), "{:?}", a.diagnostics());
    assert_eq!(
        target(&a, source, "Origin;"),
        Some(source.find("Origin {").unwrap())
    );
    assert_eq!(
        target(&a, source, "Item FromAncestor"),
        Some(source.find("Item;").unwrap())
    );
    assert_eq!(
        target(&a, source, "Before FromLocal"),
        Some(source.find("string Before").unwrap() + 7)
    );
    assert_eq!(labels(&a, source, "typedef End::"), ["Before", "Item"]);
}

#[test]
fn cycles_terminate_and_do_not_resolve_missing_members() {
    let source = r#"
interface A;
interface B : A { typedef long Found; };
interface A : B {};
typedef A::Missing Never;
typedef A::Found Present;
"#;
    let a = analyze(source);
    assert_eq!(target(&a, source, "Missing Never"), None);
    assert_eq!(
        target(&a, source, "Found Present"),
        Some(source.find("Found;").unwrap())
    );
    assert_eq!(labels(&a, source, "typedef A::"), ["Found"]);
}

#[test]
fn inherited_struct_members_and_supported_interface_types_are_visible() {
    let source = r#"
struct Parent { long value; };
struct Child : Parent { short extra; };
interface Base { typedef long Code; };
valuetype Value { factory init(); };
valuetype Derived : Value supports Base { public Code data; };
"#;
    let a = analyze(source);
    assert!(a.diagnostics().is_empty(), "{:?}", a.diagnostics());
    assert_eq!(
        target(&a, source, "Code data"),
        Some(source.find("Code;").unwrap())
    );
    assert!(labels(&a, source, "struct Child : Parent {").contains(&"value".into()));
    assert!(
        !labels(&a, source, "valuetype Derived : Value supports Base {").contains(&"init".into())
    );
}
