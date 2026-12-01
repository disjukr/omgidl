//! Editor queries for one preprocessed translation unit, in physical file coordinates.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use crate::preprocessor::{Location, PpDiagnostic, Preprocessed};
use crate::{KEYWORDS, Parsed, Span, Symbol, TokenKind, parse};

pub struct Analysis {
    pub preprocessed: Preprocessed,
    pub parsed: Parsed,
    scopes: Scopes,
}

#[derive(Debug, Serialize)]
pub struct Completion {
    pub label: String,
    pub kind: String,
}

impl Analysis {
    pub fn new(preprocessed: Preprocessed) -> Self {
        let parsed = parse(&preprocessed.text);
        let scopes = Scopes::new(&parsed, &preprocessed.text);
        Self {
            preprocessed,
            parsed,
            scopes,
        }
    }

    pub fn diagnostics(&self) -> Vec<PpDiagnostic> {
        let mut diagnostics = self.preprocessed.diagnostics.clone();
        diagnostics.extend(self.parsed.diagnostics.iter().map(|d| PpDiagnostic {
            message: d.message.clone(),
            location: self.location(d.span),
        }));
        diagnostics
    }

    pub fn include_at(&self, file: &str, offset: usize) -> Option<&crate::preprocessor::Include> {
        self.preprocessed.includes.iter().find(|include| {
            include.location.file == file
                && (include.location.start..include.location.end).contains(&offset)
        })
    }

    pub fn definition(&self, file: &str, offset: usize) -> Option<Location> {
        if let Some(include) = self.include_at(file, offset) {
            return include.resolved.as_ref().map(|file| Location {
                file: file.clone(),
                start: 0,
                end: 0,
            });
        }
        self.preprocessed
            .offsets(file, offset)
            .into_iter()
            .find_map(|at| {
                let tokens = &self.parsed.tokens;
                let after = tokens.partition_point(|t| t.span.start <= at);
                let index = (0..after).rev().take(2).find(|&i| {
                    tokens[i].kind == TokenKind::Identifier && at <= tokens[i].span.end
                })?;
                let span = tokens[index].span;
                if let Some(&decl) = self.scopes.declarations.get(&span) {
                    let symbol = &self.parsed.symbols[decl];
                    let local = self
                        .scopes
                        .entries
                        .get(&symbol.scope)?
                        .members
                        .get(&symbol.name)?;
                    return Some(self.location(self.parsed.symbols[*local].name_span));
                }

                let (absolute, names) = self.path_ending_at(index);
                let decl = self.scopes.resolve(
                    &self.parsed.symbols,
                    &self.scope_at(at),
                    absolute,
                    &names,
                )?;
                Some(self.location(self.parsed.symbols[decl].name_span))
            })
    }

    pub fn completions(&self, file: &str, offset: usize) -> Vec<Completion> {
        let Some(at) = self.preprocessed.offsets(file, offset).into_iter().next() else {
            return Vec::new();
        };
        let scope = self.scope_at(at);
        let tokens = &self.parsed.tokens;
        let mut before = tokens.partition_point(|t| t.span.start < at);
        if before > 0
            && tokens[before - 1].kind == TokenKind::Identifier
            && at <= tokens[before - 1].span.end
        {
            before -= 1; // The editor filters the partially typed final identifier.
        }

        let mut members = BTreeMap::new();
        let qualified = before > 0 && tokens[before - 1].kind == TokenKind::Scope;
        if qualified {
            let target = if before >= 2 && tokens[before - 2].kind == TokenKind::Identifier {
                let (absolute, path) = self.path_ending_at(before - 2);
                let Some(decl) = self
                    .scopes
                    .resolve(&self.parsed.symbols, &scope, absolute, &path)
                else {
                    return Vec::new();
                };
                qualified_name(&self.parsed.symbols[decl])
            } else {
                Vec::new()
            };
            self.scopes.add_members(&target, &mut members);
        } else {
            for depth in (0..=scope.len()).rev() {
                self.scopes.add_members(&scope[..depth], &mut members);
            }
        }
        let mut choices = BTreeMap::new();
        for id in members.into_values().filter_map(Binding::unique) {
            let symbol = &self.parsed.symbols[id];
            let label = &self.preprocessed.text[symbol.name_span.start..symbol.name_span.end];
            choices.insert(label, symbol.kind.as_str());
        }
        if !qualified {
            for &keyword in KEYWORDS {
                choices.entry(keyword).or_insert("keyword");
            }
        }
        choices
            .into_iter()
            .map(|(label, kind)| Completion {
                label: label.into(),
                kind: kind.into(),
            })
            .collect()
    }

    fn location(&self, span: Span) -> Location {
        self.preprocessed.location(span.start, span.end)
    }

    fn scope_at(&self, at: usize) -> Vec<String> {
        self.parsed
            .symbols
            .iter()
            .filter(|s| {
                s.body_span
                    .is_some_and(|body| (body.start..=body.end).contains(&at))
            })
            .max_by_key(|s| s.scope.len())
            .map(qualified_name)
            .unwrap_or_default()
    }

    fn path_ending_at(&self, mut i: usize) -> (bool, Vec<&str>) {
        let tokens = &self.parsed.tokens;
        let mut names = Vec::new();
        let absolute = loop {
            let span = tokens[i].span;
            names.push(canonical(&self.preprocessed.text[span.start..span.end]));
            if i == 0 || tokens[i - 1].kind != TokenKind::Scope {
                break false;
            }
            if i < 2 || tokens[i - 2].kind != TokenKind::Identifier {
                break true;
            }
            i -= 2;
        };
        names.reverse();
        (absolute, names)
    }
}

fn qualified_name(symbol: &Symbol) -> Vec<String> {
    let mut path = symbol.scope.clone();
    path.push(symbol.name.clone());
    path
}

fn canonical(name: &str) -> &str {
    name.strip_prefix('_').unwrap_or(name)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    Unique(usize),
    Ambiguous,
}

impl Binding {
    fn unique(self) -> Option<usize> {
        match self {
            Self::Unique(id) => Some(id),
            Self::Ambiguous => None,
        }
    }
    fn merge(&mut self, id: usize) {
        if *self != Self::Unique(id) {
            *self = Self::Ambiguous;
        }
    }
}

// Member IDs point at declarations, so reaching the same declaration along two
// inheritance paths (a diamond) does not introduce an ambiguity.
#[derive(Default)]
struct Scope {
    members: BTreeMap<String, usize>,
    bases: Vec<Vec<String>>,
}

#[derive(Default)]
struct Scopes {
    entries: HashMap<Vec<String>, Scope>,
    declarations: HashMap<Span, usize>,
    value_initializers: HashSet<usize>,
}

impl Scopes {
    fn new(parsed: &Parsed, source: &str) -> Self {
        let mut index = Self::default();
        for (id, symbol) in parsed.symbols.iter().enumerate() {
            index.declarations.insert(symbol.name_span, id);
            // Value initializers belong to their declaring scope (§7.4.5.4.1.3).
            if symbol.kind == "factory"
                && let Some((parent, outer)) = symbol.scope.split_last()
                && let Some(parent_id) =
                    index.entries.get(outer).and_then(|s| s.members.get(parent))
                && matches!(
                    parsed.symbols[*parent_id].kind.as_str(),
                    "valuetype" | "eventtype"
                )
            {
                index.value_initializers.insert(id);
            }
            let scope = index.entries.entry(symbol.scope.clone()).or_default();
            scope
                .members
                .entry(symbol.name.clone())
                .and_modify(|earlier| {
                    if parsed.symbols[*earlier].forward && !symbol.forward {
                        *earlier = id;
                    }
                })
                .or_insert(id);
        }

        for symbol in parsed.symbols.iter().filter(|s| !s.bases.is_empty()) {
            let mut bases = Vec::new();
            for span in &symbol.bases {
                // The parser identified this scoped name in a base or supports clause.
                let start = parsed.tokens.partition_point(|t| t.span.start < span.start);
                let end = parsed.tokens.partition_point(|t| t.span.end <= span.end);
                let path = &parsed.tokens[start..end];
                let absolute = path.first().is_some_and(|t| t.kind == TokenKind::Scope);
                let names: Vec<_> = path
                    .iter()
                    .filter(|t| t.kind == TokenKind::Identifier)
                    .map(|t| canonical(&source[t.span.start..t.span.end]))
                    .collect();
                if let Some(base) = index.resolve(&parsed.symbols, &symbol.scope, absolute, &names)
                {
                    let base = &parsed.symbols[base];
                    if valid_base(&symbol.kind, &base.kind) {
                        bases.push(qualified_name(base));
                    }
                }
            }
            index
                .entries
                .entry(qualified_name(symbol))
                .or_default()
                .bases = bases;
        }
        index
    }

    // Visit each reachable scope once, even when editing a cyclic inheritance list.
    // A direct declaration can hide an entire branch for a single-name lookup.
    fn walk<'a>(&'a self, start: &[String], mut descend: impl FnMut(&'a Scope, bool) -> bool) {
        let mut pending = vec![start];
        let mut visited = HashSet::new();
        while let Some(path) = pending.pop() {
            if visited.insert(path)
                && let Some(scope) = self.entries.get(path)
                && descend(scope, path != start)
            {
                pending.extend(scope.bases.iter().map(Vec::as_slice));
            }
        }
    }

    // Absent entries permit searching the enclosing lexical scope. An ambiguous
    // entry must stop that search just as a unique declaration would.
    fn lookup(&self, scope: &[String], name: &str) -> Option<Binding> {
        let local = self.entries.get(scope)?;
        if let Some(id) = local.members.get(name) {
            return Some(Binding::Unique(*id));
        }
        if local.bases.is_empty() {
            return None;
        }
        let mut found = None;
        self.walk(scope, |scope, inherited| {
            if let Some(&id) = scope.members.get(name)
                && !(inherited && self.value_initializers.contains(&id))
            {
                found.get_or_insert(Binding::Unique(id)).merge(id);
                false
            } else {
                true
            }
        });
        found
    }

    fn resolve(
        &self,
        symbols: &[Symbol],
        scope: &[String],
        absolute: bool,
        path: &[&str],
    ) -> Option<usize> {
        let (first, rest) = path.split_first()?;
        let depth = if absolute { 0 } else { scope.len() };
        let mut id = (0..=depth)
            .rev()
            .find_map(|n| self.lookup(&scope[..n], first))?
            .unique()?;
        for name in rest {
            id = self.lookup(&qualified_name(&symbols[id]), name)?.unique()?;
        }
        Some(id)
    }

    fn add_members<'a>(&'a self, path: &[String], visible: &mut BTreeMap<&'a str, Binding>) {
        let mut inherited = BTreeMap::new();
        self.walk(path, |scope, from_base| {
            for (name, &id) in &scope.members {
                if from_base && self.value_initializers.contains(&id) {
                    continue;
                }
                inherited
                    .entry(name.as_str())
                    .and_modify(|previous: &mut Binding| previous.merge(id))
                    .or_insert(Binding::Unique(id));
            }
            true
        });
        for (name, id) in inherited {
            // Only collisions require walking the graph again with hiding rules.
            visible.entry(name).or_insert_with(|| match id {
                Binding::Unique(_) => id,
                Binding::Ambiguous => self.lookup(path, name).unwrap_or(Binding::Ambiguous),
            });
        }
    }
}

fn valid_base(derived: &str, base: &str) -> bool {
    derived == base
        || matches!(
            (derived, base),
            (
                "valuetype" | "eventtype",
                "interface" | "valuetype" | "eventtype"
            ) | ("component" | "home", "interface")
        )
}
