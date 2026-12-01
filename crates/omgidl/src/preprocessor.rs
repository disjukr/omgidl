//! IDL preprocessing with a caller-supplied include resolver and physical source locations.

mod condition;
mod macros;
#[cfg(test)]
mod tests;
mod tokens;

use self::tokens::{Kind, Source, Token, joined, significant, tokens, trimmed};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::future::{Future, ready};
use std::ops::Range;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Location {
    pub file: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PpDiagnostic {
    pub message: String,
    pub location: Location,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Include {
    pub target: String,
    pub angled: bool,
    pub location: Location,
    pub resolved: Option<String>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Pragma {
    pub text: String,
    pub location: Location,
}

#[derive(Debug)]
struct Segment {
    output: Range<usize>,
    origin: Location,
    copied: bool,
}

#[derive(Debug)]
pub struct Preprocessed {
    pub text: String,
    pub diagnostics: Vec<PpDiagnostic>,
    pub includes: Vec<Include>,
    pub pragmas: Vec<Pragma>,
    segments: Vec<Segment>,
    eof: Location,
}

impl Preprocessed {
    /// Ranges are half-open UTF-8 byte ranges. For a cross-file span the
    /// first token supplies the primary location. Synthetic tokens select their invocation.
    pub fn location(&self, start: usize, end: usize) -> Location {
        let i = self.segments.partition_point(|s| s.output.end <= start);
        let Some(first) = self.segments.get(i) else {
            return self.eof.clone();
        };
        let mut loc = first.origin.clone();
        if first.copied {
            loc.start += start.saturating_sub(first.output.start);
            loc.end = loc.start + end.saturating_sub(start).min(first.output.end - start);
        }
        if end > first.output.end {
            let j = self.segments.partition_point(|s| s.output.end < end);
            if let Some(last) = self.segments.get(j)
                && last.origin.file == loc.file
                && last.origin.end >= loc.start
            {
                let physical_end = if last.copied {
                    last.origin.start + end - last.output.start
                } else {
                    last.origin.end
                };
                loc.end = physical_end.max(loc.end);
            }
        }
        loc
    }

    /// A file may occur more than once in a translation unit. Exact copied
    /// locations take priority over macro expansions covering the same byte.
    pub fn offsets(&self, file: &str, physical_offset: usize) -> Vec<usize> {
        let mut found = Vec::new();
        let mut expanded = Vec::new();
        for s in &self.segments {
            if s.origin.file == file && (s.origin.start..=s.origin.end).contains(&physical_offset) {
                let offset = if s.copied {
                    s.output.start + physical_offset - s.origin.start
                } else if physical_offset == s.origin.end {
                    s.output.end
                } else {
                    s.output.start
                };
                let offsets = if s.copied { &mut found } else { &mut expanded };
                if offsets.last() != Some(&offset) {
                    offsets.push(offset);
                }
            }
        }
        if file == self.eof.file
            && physical_offset == self.eof.end
            && found.last() != Some(&self.text.len())
        {
            found.push(self.text.len());
        }
        if found.is_empty() {
            return expanded;
        }
        if !expanded.is_empty() {
            let copied: HashSet<_> = found.iter().copied().collect();
            found.extend(
                expanded
                    .into_iter()
                    .filter(|offset| !copied.contains(offset)),
            );
        }
        found
    }

    fn append(&mut self, text: &str, origin: Location, copied: bool) {
        if text.is_empty() {
            return;
        }
        let at = self.text.len();
        self.text.push_str(text);
        if let Some(last) = self.segments.last_mut() {
            if copied
                && last.copied
                && last.origin.file == origin.file
                && last.origin.end == origin.start
            {
                last.output.end = self.text.len();
                last.origin.end = origin.end;
                return;
            }
            if !copied && !last.copied && last.origin == origin {
                last.output.end = self.text.len();
                return;
            }
        }
        self.segments.push(Segment {
            output: at..self.text.len(),
            origin,
            copied,
        });
    }
}

/// `resolve(including_file, target, angled)` returns a stable file ID and its text.
/// Macro definitions and include guards share one translation-unit environment.
pub fn preprocess(
    file: &str,
    source: &str,
    mut resolve: impl FnMut(&str, &str, bool) -> Option<(String, String)>,
) -> Preprocessed {
    // Resolution is the sole suspension point. A ready resolver completes the
    // whole translation in one poll and does not require an async runtime.
    let result = preprocess_async(file, source, |from, target, angled| {
        ready(Ok::<_, Infallible>(resolve(from, target, angled)))
    });
    match pin!(result).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Ok(output)) => output,
        Poll::Ready(Err(never)) => match never {},
        Poll::Pending => unreachable!("synchronous include resolver suspended"),
    }
}

/// Read each active include in translation order, preserving macros and conditionals
/// across suspension. Missing files yield diagnostics; resolver errors abort the analysis.
pub async fn preprocess_async<F, E>(
    file: &str,
    source: &str,
    resolve: impl FnMut(&str, &str, bool) -> F,
) -> Result<Preprocessed, E>
where
    F: Future<Output = Result<Option<(String, String)>, E>>,
{
    let mut pp = Processor {
        result: Preprocessed {
            text: String::new(),
            diagnostics: Vec::new(),
            includes: Vec::new(),
            pragmas: Vec::new(),
            segments: Vec::new(),
            eof: Location {
                file: file.into(),
                start: source.len(),
                end: source.len(),
            },
        },
        macros: HashMap::new(),
        once: HashSet::new(),
        stack: Vec::new(),
        revision: 0,
        resolve,
        remaining_includes: 2048,
    };
    pp.file(file, source).await?;
    Ok(pp.result)
}

#[derive(Clone, PartialEq, Eq)]
struct Macro {
    params: Option<Vec<String>>,
    replacement: Vec<(Kind, String)>,
}

struct Branch {
    parent: bool,
    taken: bool,
    active: bool,
    saw_else: bool,
    opening: Range<usize>,
}

struct Processor<R> {
    result: Preprocessed,
    macros: HashMap<String, Macro>,
    once: HashSet<String>,
    stack: Vec<(String, usize)>,
    revision: usize,
    resolve: R,
    remaining_includes: usize,
}

impl<R> Processor<R> {
    fn error(&mut self, source: &Source, span: Range<usize>, message: impl Into<String>) {
        self.result.diagnostics.push(PpDiagnostic {
            message: message.into(),
            location: source.location(span),
        });
    }

    fn defined(&self, name: &str) -> bool {
        matches!(name, "__FILE__" | "__LINE__") || self.macros.contains_key(name)
    }
}

impl<R, F, E> Processor<R>
where
    R: FnMut(&str, &str, bool) -> F,
    F: Future<Output = Result<Option<(String, String)>, E>>,
{
    async fn file(&mut self, id: &str, input: &str) -> Result<(), E> {
        self.stack.push((id.into(), self.revision));
        let mut source = Source::new(id, input);
        if input.ends_with('\\') {
            self.error(
                &source,
                source.text.len() - 1..source.text.len(),
                "backslash at end of file",
            );
        }
        let (tokens, comment) = tokens(&source.text);
        if let Some(at) = comment {
            self.error(&source, at..at + 2, "unterminated block comment");
        }
        let mut branches: Vec<Branch> = Vec::new();
        let mut code = Vec::new();
        for line in tokens.split_inclusive(|t| t.kind == Kind::Newline) {
            let active = branches.last().is_none_or(|b| b.active);
            let first = line.iter().position(|t| !t.trivia());
            if let Some(hash) = first.filter(|&i| line[i].text == "#") {
                self.flush(&source, &mut code);
                self.directive(&mut source, &line[hash..], &mut branches, active)
                    .await?;
                for t in line.iter().cloned() {
                    source.emit(&t.inactive(), &mut self.result);
                }
            } else if active {
                code.extend_from_slice(line);
            } else {
                for t in line.iter().cloned() {
                    source.emit(&t.inactive(), &mut self.result);
                }
            }
        }
        self.flush(&source, &mut code);
        for branch in branches {
            self.error(&source, branch.opening, "missing #endif");
        }
        self.stack.pop();
        Ok(())
    }

    fn flush(&mut self, source: &Source, code: &mut Vec<Token>) {
        if code.is_empty() {
            return;
        }
        let expanded = self.expand(source, std::mem::take(code));
        let mut previous: Option<&Token> = None;
        for token in &expanded {
            // Once tokenized, adjacent preprocessing tokens must stay distinct.
            if let Some(prev) = previous
                && !token.trivia()
                && !prev.trivia()
                && (!prev.copied || !token.copied || prev.span.end != token.span.start)
            {
                self.result.append(
                    " ",
                    source.location(token.span.start..token.span.start),
                    false,
                );
            }
            source.emit(token, &mut self.result);
            previous = Some(token);
        }
    }

    async fn directive(
        &mut self,
        source: &mut Source<'_>,
        line: &[Token],
        branches: &mut Vec<Branch>,
        active: bool,
    ) -> Result<(), E> {
        let Some((idx, name)) = line.iter().enumerate().skip(1).find(|(_, t)| !t.trivia()) else {
            return Ok(());
        };
        let args = trimmed(&line[idx + 1..]);
        let span = line[0].span.start..args.last().unwrap_or(name).span.end;
        match name.text.as_str() {
            "if" | "ifdef" | "ifndef" => {
                let yes = active
                    && if name.text == "if" {
                        self.condition(source, args, span.clone())
                    } else if let [arg] = args {
                        if arg.kind == Kind::Word {
                            self.defined(&arg.text) != (name.text == "ifndef")
                        } else {
                            self.error(source, span.clone(), "expected a macro name");
                            false
                        }
                    } else {
                        self.error(source, span.clone(), "expected a macro name");
                        false
                    };
                branches.push(Branch {
                    parent: active,
                    taken: yes,
                    active: yes,
                    saw_else: false,
                    opening: span,
                });
            }
            "elif" | "else" => {
                let Some(branch) = branches.last_mut() else {
                    self.error(source, span, format!("#{} without #if", name.text));
                    return Ok(());
                };
                if branch.saw_else {
                    self.error(source, span.clone(), format!("#{} after #else", name.text));
                    branch.active = false;
                    return Ok(());
                }
                branch.saw_else = name.text == "else";
                if branch.saw_else && !args.is_empty() {
                    self.error(source, span.clone(), "unexpected tokens after #else");
                }
                branch.active = branch.parent
                    && !branch.taken
                    && (branch.saw_else || self.condition(source, args, span));
                branch.taken |= branch.active;
            }
            "endif" => {
                if branches.pop().is_none() {
                    self.error(source, span, "#endif without #if");
                } else if !args.is_empty() {
                    self.error(source, span, "unexpected tokens after #endif");
                }
            }
            _ if !active => {}
            "define" => self.define(source, args, span),
            "undef" => match args {
                [arg] if arg.kind == Kind::Word => {
                    if self.macros.remove(&arg.text).is_some() {
                        self.revision += 1;
                    }
                }
                _ => self.error(source, span, "expected a macro name"),
            },
            "include" => self.include(source, args, span).await?,
            "line" => {
                let expanded = self.expand(source, args.to_vec());
                let mut values = significant(&expanded);
                let number = values.next().and_then(|t| t.text.parse::<i32>().ok());
                let file = values.next();
                if let Some(n) = number.filter(|&n| n > 0)
                    && file.is_none_or(|f| {
                        f.text.len() >= 2 && f.text.starts_with('"') && f.text.ends_with('"')
                    })
                    && values.next().is_none()
                {
                    let end = line.last().unwrap().span.end;
                    source.line_adjustment = i64::from(n) - source.line(end);
                    if let Some(f) = file {
                        source.display_file = f.text[1..f.text.len() - 1].to_owned();
                    }
                } else {
                    self.error(
                        source,
                        span,
                        "expected a line number and optional filename after #line",
                    );
                }
            }
            "error" => self.error(source, span, format!("#error {}", joined(args))),
            "pragma" => {
                let text = joined(args);
                if text == "once" {
                    self.once.insert(source.id.into());
                }
                self.result.pragmas.push(Pragma {
                    text,
                    location: source.location(span),
                });
            }
            _ => self.error(
                source,
                span,
                format!("unsupported preprocessing directive #{}", name.text),
            ),
        }
        Ok(())
    }

    fn define(&mut self, source: &Source, args: &[Token], span: Range<usize>) {
        let Some(name) = args.first().filter(|t| t.kind == Kind::Word) else {
            self.error(source, span, "expected a macro name");
            return;
        };
        let mut replacement = &args[1..];
        let mut params = None;
        // No whitespace is permitted between the macro name and '(' in a definition.
        if replacement.first().is_some_and(|t| t.text == "(") {
            let Some(close) = replacement.iter().position(|t| t.text == ")") else {
                self.error(source, span, "missing ')' in macro definition");
                return;
            };
            let mut names = Vec::new();
            let list = trimmed(&replacement[1..close]);
            if !list.is_empty() {
                for param in list.split(|t| t.text == ",") {
                    let param = trimmed(param);
                    if param.len() != 1
                        || param[0].kind != Kind::Word
                        || names.contains(&param[0].text)
                    {
                        self.error(source, span, "expected unique macro parameter names");
                        return;
                    }
                    names.push(param[0].text.clone());
                }
            }
            params = Some(names);
            replacement = &replacement[close + 1..];
        }
        let replacement = trimmed(replacement)
            .iter()
            .map(|t| (t.kind, t.text.clone()))
            .collect();
        let def = Macro {
            params,
            replacement,
        };
        if self.macros.get(&name.text) != Some(&def) {
            self.macros.insert(name.text.clone(), def);
            self.revision += 1;
        }
    }

    async fn include(
        &mut self,
        source: &Source<'_>,
        args: &[Token],
        directive: Range<usize>,
    ) -> Result<(), E> {
        let Some(first) = args.first() else {
            self.error(source, directive, "missing include path");
            return Ok(());
        };
        let arg_span = first.span.start..args.last().unwrap().span.end;
        let direct = matches!(first.text.as_bytes().first(), Some(b'"' | b'<'));
        let expanded;
        let path = if direct {
            args
        } else {
            expanded = self.expand(source, args.to_vec());
            trimmed(&expanded)
        };
        let arg = joined(path);
        let (target, angled) =
            if path.len() == 1 && arg.starts_with('"') && arg.ends_with('"') && arg.len() > 2 {
                (&arg[1..arg.len() - 1], false)
            } else if arg.starts_with('<')
                && arg.ends_with('>')
                && arg.len() > 2
                && !arg[1..arg.len() - 1].contains('>')
            {
                (&arg[1..arg.len() - 1], true)
            } else {
                self.error(
                    source,
                    arg_span,
                    "expected a quoted or angle-bracket include path",
                );
                return Ok(());
            };
        let resolved = (self.resolve)(source.id, target, angled).await?;
        self.result.includes.push(Include {
            target: target.into(),
            angled,
            location: source.location(arg_span.clone()),
            resolved: resolved.as_ref().map(|(id, _)| id.clone()),
        });
        let Some((id, content)) = resolved else {
            self.error(
                source,
                arg_span,
                format!("include file not found: {target}"),
            );
            return Ok(());
        };
        if self.once.contains(&id) {
            return Ok(());
        }
        // A guarded cycle may legitimately re-enter a file with a changed macro environment.
        if self
            .stack
            .iter()
            .any(|(f, rev)| f == &id && *rev == self.revision)
        {
            self.error(source, arg_span, format!("recursive include of {target}"));
            return Ok(());
        }
        if self.stack.len() >= 64 || self.remaining_includes == 0 {
            self.error(source, arg_span, "include expansion limit exceeded");
            return Ok(());
        }
        self.remaining_includes -= 1;
        Box::pin(self.file(&id, &content)).await
    }
}
