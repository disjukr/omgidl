use omgidl::{KEYWORDS, TokenKind, parse, preprocessor::preprocess};
use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn language_gallery_parses_and_demonstrates_every_keyword() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/language");
    let mut chapters = BTreeSet::new();
    for entry in fs::read_dir(&root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "idl") {
            chapters.insert(path.file_name().unwrap().to_str().unwrap().to_owned());
        }
    }
    for chapter in &chapters {
        let source = fs::read_to_string(root.join(chapter)).unwrap();
        let pp = preprocess(chapter, &source, |_, target, _| {
            Some((
                target.to_owned(),
                fs::read_to_string(root.join(target)).ok()?,
            ))
        });
        assert!(pp.diagnostics.is_empty(), "{chapter}: {:?}", pp.diagnostics);
        let tree = parse(&pp.text);
        if let Some(diagnostic) = tree.diagnostics.first() {
            let origin = pp.location(diagnostic.span.start, diagnostic.span.end);
            panic!("{chapter}: {origin:?}: {}", diagnostic.message);
        }
        if chapter == "all.idl" {
            let mut covered = BTreeSet::from([chapter.clone()]);
            covered.extend(pp.includes.iter().filter_map(|i| i.resolved.clone()));
            assert_eq!(covered, chapters);
            let words: BTreeSet<_> = tree
                .tokens
                .iter()
                .filter(|t| t.kind == TokenKind::Keyword)
                .map(|t| &pp.text[t.span.start..t.span.end])
                .collect();
            for keyword in KEYWORDS {
                assert!(words.contains(keyword), "missing {keyword}");
            }
        }
    }
    assert!(chapters.contains("all.idl"));
}
