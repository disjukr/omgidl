use super::{Kind, Processor, Source, Token, tokens, trimmed};
use std::collections::VecDeque;
use std::sync::Arc;

impl<R> Processor<R> {
    pub(super) fn expand(&mut self, source: &Source, input: Vec<Token>) -> Vec<Token> {
        let mut budget = 1_000_000;
        self.expand_inner(source, input, &mut budget, 0)
    }

    fn expand_inner(
        &mut self,
        source: &Source,
        input: Vec<Token>,
        budget: &mut usize,
        depth: usize,
    ) -> Vec<Token> {
        let mut pending: VecDeque<Token> = input.into();
        let mut out = Vec::new();
        while let Some(name) = pending.pop_front() {
            if name.kind != Kind::Word || name.hidden.iter().any(|h| h.as_ref() == name.text) {
                out.push(name);
                continue;
            }
            if matches!(name.text.as_str(), "__FILE__" | "__LINE__") {
                let (kind, text) = if name.text == "__FILE__" {
                    let filename = source
                        .display_file
                        .replace('\\', "\\\\")
                        .replace('"', "\\\"");
                    (Kind::Quoted, format!("\"{filename}\""))
                } else {
                    (
                        Kind::Number,
                        (source.line(name.span.start) + source.line_adjustment).to_string(),
                    )
                };
                out.push(Token {
                    kind,
                    text,
                    copied: false,
                    ..name
                });
                continue;
            }
            let Some(def) = self.macros.get(&name.text).cloned() else {
                out.push(name);
                continue;
            };
            let mut invocation = name.span.clone();
            let mut arguments = Vec::new();
            if let Some(params) = &def.params {
                let Some(open) = pending.iter().position(|t| !t.trivia()) else {
                    out.push(name);
                    continue;
                };
                if pending[open].text != "(" {
                    out.push(name);
                    continue;
                }
                let mut nested = 0;
                let mut close = None;
                for (i, t) in pending.iter().enumerate().skip(open + 1) {
                    match t.text.as_str() {
                        "(" => nested += 1,
                        ")" if nested == 0 => {
                            close = Some(i);
                            break;
                        }
                        ")" => nested -= 1,
                        _ => {}
                    }
                }
                let Some(close) = close else {
                    self.error(
                        source,
                        invocation,
                        format!("unterminated invocation of {}", name.text),
                    );
                    out.push(name);
                    continue;
                };
                invocation.end = pending[close].span.end.max(invocation.end);
                let mut arg = Vec::new();
                for t in pending
                    .drain(..=close)
                    .skip(open + 1)
                    .take(close - open - 1)
                {
                    match t.text.as_str() {
                        "," if nested == 0 => {
                            arguments.push(std::mem::take(&mut arg));
                            continue;
                        }
                        "(" => nested += 1,
                        ")" => nested -= 1,
                        _ => {}
                    }
                    arg.push(t);
                }
                if !params.is_empty() || !arguments.is_empty() || !trimmed(&arg).is_empty() {
                    arguments.push(arg);
                }
                if params.len() != arguments.len() {
                    self.error(
                        source,
                        invocation,
                        format!("{} expects {} macro arguments", name.text, params.len()),
                    );
                    out.push(name);
                    continue;
                }
            }
            if depth >= 64 || name.hidden.len() >= 128 || *budget <= def.replacement.len() {
                self.error(source, invocation, "macro expansion limit exceeded");
                out.push(name);
                out.extend(pending);
                break;
            }
            *budget -= def.replacement.len() + 1;
            let mut replacements: Vec<Token> = def
                .replacement
                .iter()
                .map(|(kind, text)| Token {
                    text: text.clone(),
                    kind: *kind,
                    span: invocation.clone(),
                    copied: false,
                    hidden: Vec::new(),
                })
                .collect();
            if let Some(params) = &def.params {
                // Arguments next to # or ## are substituted without expansion.
                let mut expanded_args: Vec<Option<Vec<Token>>> = vec![None; arguments.len()];
                let mut substituted = Vec::new();
                let mut i = 0;
                while i < replacements.len() {
                    let t = &replacements[i];
                    if t.text == "#" {
                        let next = replacements[i + 1..]
                            .iter()
                            .position(|p| !p.trivia())
                            .map(|j| i + 1 + j);
                        if let Some((j, arg)) = next.and_then(|j| {
                            params
                                .iter()
                                .position(|p| p == &replacements[j].text)
                                .map(|a| (j, a))
                        }) {
                            let mut quoted = String::from("\"");
                            let mut space = false;
                            for raw in trimmed(&arguments[arg]) {
                                if raw.trivia() {
                                    space = true;
                                    continue;
                                }
                                if space {
                                    quoted.push(' ');
                                    space = false;
                                }
                                for c in raw.text.chars() {
                                    if raw.kind == Kind::Quoted && matches!(c, '"' | '\\') {
                                        quoted.push('\\');
                                    }
                                    quoted.push(c);
                                }
                            }
                            quoted.push('"');
                            substituted.push(Token {
                                text: quoted,
                                kind: Kind::Quoted,
                                ..t.clone()
                            });
                            i = j + 1;
                            continue;
                        }
                        self.error(source, invocation.clone(), "'#' requires a macro parameter");
                    }
                    if let Some(arg) = params.iter().position(|p| p == &t.text) {
                        let paste = replacements[..i]
                            .iter()
                            .rev()
                            .find(|p| !p.trivia())
                            .is_some_and(|p| p.text == "##")
                            || replacements[i + 1..]
                                .iter()
                                .find(|p| !p.trivia())
                                .is_some_and(|p| p.text == "##");
                        let argument = if paste {
                            trimmed(&arguments[arg])
                        } else {
                            let expanded = expanded_args[arg].get_or_insert_with(|| {
                                self.expand_inner(source, arguments[arg].clone(), budget, depth + 1)
                            });
                            trimmed(expanded)
                        };
                        if argument.len() > *budget {
                            self.error(
                                source,
                                invocation.clone(),
                                "macro expansion limit exceeded",
                            );
                            out.push(name);
                            out.extend(pending);
                            return out;
                        }
                        *budget -= argument.len();
                        if paste && argument.is_empty() {
                            substituted.push(Token {
                                kind: Kind::Punct,
                                text: String::new(),
                                ..t.clone()
                            });
                        } else {
                            substituted.extend_from_slice(argument);
                        }
                    } else {
                        substituted.push(t.clone());
                    }
                    i += 1;
                }
                replacements = substituted;
            }
            let mut pasted: Vec<Token> = Vec::new();
            let mut it = replacements.into_iter();
            while let Some(t) = it.next() {
                if t.text != "##" {
                    pasted.push(t);
                    continue;
                }
                while pasted.last().is_some_and(|p| p.trivia()) {
                    pasted.pop();
                }
                let Some(left) = pasted.pop() else {
                    self.error(source, invocation.clone(), "missing left operand for '##'");
                    continue;
                };
                let Some(right) = it.by_ref().find(|p| !p.trivia()) else {
                    self.error(source, invocation.clone(), "missing right operand for '##'");
                    pasted.push(left);
                    break;
                };
                let combined = left.text + &right.text;
                if combined.is_empty() {
                    pasted.push(Token {
                        text: combined,
                        ..t
                    });
                    continue;
                }
                let (parts, _) = tokens(&combined);
                if parts.len() != 1 || parts[0].trivia() {
                    self.error(
                        source,
                        invocation.clone(),
                        "'##' did not produce a single preprocessing token",
                    );
                }
                pasted.push(Token {
                    kind: parts[0].kind,
                    text: combined,
                    ..t
                });
            }
            let hidden_name: Arc<str> = name.text.into();
            for mut t in pasted.into_iter().rev().filter(|t| !t.text.is_empty()) {
                for h in &name.hidden {
                    if !t.hidden.contains(h) {
                        t.hidden.push(h.clone());
                    }
                }
                t.hidden.push(hidden_name.clone());
                pending.push_front(t);
            }
        }
        out
    }
}
