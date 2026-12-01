use super::{Location, Preprocessed};
use std::ops::Range;
use std::sync::Arc;

// Translation phase 2 removes backslash-newline before tokenization. Keep
// breakpoints so a copied token crossing a splice maps each byte precisely.
pub(super) struct Source<'a> {
    pub(super) id: &'a str,
    pub(super) text: String,
    runs: Vec<(usize, usize)>, // (logical start, physical start)
    line_starts: Vec<usize>,
    pub(super) display_file: String,
    // #line affects the predefined macros, never the editor's physical coordinates.
    pub(super) line_adjustment: i64,
}

impl<'a> Source<'a> {
    pub(super) fn new(id: &'a str, input: &str) -> Self {
        let mut text = String::new();
        let mut runs = vec![(0, 0)];
        let mut copied = 0;
        for (slash, _) in input.match_indices('\\') {
            let tail = &input[slash + 1..];
            let count = if tail.starts_with("\r\n") {
                3
            } else if tail.starts_with(['\r', '\n']) {
                2
            } else {
                continue;
            };
            text.push_str(&input[copied..slash]);
            copied = slash + count;
            runs.push((text.len(), copied));
        }
        text.push_str(&input[copied..]);
        let mut line_starts = vec![0];
        for (i, byte) in input.bytes().enumerate() {
            if byte == b'\n' || byte == b'\r' && input.as_bytes().get(i + 1) != Some(&b'\n') {
                line_starts.push(i + 1);
            }
        }
        Self {
            id,
            text,
            runs,
            line_starts,
            display_file: id.to_string(),
            line_adjustment: 0,
        }
    }

    fn physical(&self, logical: usize) -> usize {
        let (lo, physical) = self.runs[self.runs.partition_point(|&(lo, _)| lo <= logical) - 1];
        physical + logical - lo
    }

    pub(super) fn line(&self, offset: usize) -> i64 {
        let byte = self.physical(offset);
        self.line_starts.partition_point(|&s| s <= byte) as i64
    }

    pub(super) fn location(&self, span: Range<usize>) -> Location {
        let start = self.physical(span.start);
        let end = if span.is_empty() {
            start
        } else {
            self.physical(span.end - 1) + 1
        };
        Location {
            file: self.id.into(),
            start,
            end,
        }
    }

    pub(super) fn emit(&self, token: &Token, out: &mut Preprocessed) {
        if !token.copied {
            out.append(&token.text, self.location(token.span.clone()), false);
            return;
        }
        let mut start = token.span.start;
        let i = self.runs.partition_point(|&(lo, _)| lo <= start);
        for &(next, _) in &self.runs[i..] {
            if next >= token.span.end {
                break;
            }
            if next > start {
                out.append(
                    &token.text[start - token.span.start..next - token.span.start],
                    self.location(start..next),
                    true,
                );
            }
            start = next;
        }
        if start < token.span.end {
            out.append(
                &token.text[start - token.span.start..],
                self.location(start..token.span.end),
                true,
            );
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Word,
    Number,
    Quoted,
    Punct,
    Space,
    Newline,
}

#[derive(Clone, Debug)]
pub(super) struct Token {
    pub(super) kind: Kind,
    pub(super) text: String,
    pub(super) span: Range<usize>,
    pub(super) copied: bool,
    pub(super) hidden: Vec<Arc<str>>,
}

impl Token {
    pub(super) fn trivia(&self) -> bool {
        matches!(self.kind, Kind::Space | Kind::Newline)
    }
    pub(super) fn inactive(mut self) -> Self {
        if self.kind != Kind::Newline {
            self.kind = Kind::Space;
            self.text = " ".repeat(self.text.len());
        }
        self
    }
}

pub(super) fn name_start(c: u8) -> bool {
    c == b'_' || c.is_ascii_alphabetic() || c >= 0x80
}
fn name_part(c: u8) -> bool {
    name_start(c) || c.is_ascii_digit()
}

pub(super) fn tokens(input: &str) -> (Vec<Token>, Option<usize>) {
    let bytes = input.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut comment = None;
    while i < bytes.len() {
        let start = i;
        let c = bytes[i];
        let mut blank = false;
        let kind = if matches!(c, b'\n' | b'\r') {
            i += if input[i..].starts_with("\r\n") { 2 } else { 1 };
            Kind::Newline
        } else if comment.is_some() || input[start..].starts_with("/*") {
            if comment.is_none() {
                comment = Some(i);
                i += 2;
            }
            while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                if bytes[i..].starts_with(b"*/") {
                    i += 2;
                    comment = None;
                    break;
                }
                i += 1;
            }
            blank = true;
            Kind::Space
        } else if input[start..].starts_with("//") {
            while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                i += 1;
            }
            blank = true;
            Kind::Space
        } else if c.is_ascii_whitespace() {
            i += 1;
            while i < bytes.len()
                && bytes[i].is_ascii_whitespace()
                && !matches!(bytes[i], b'\n' | b'\r')
            {
                i += 1;
            }
            Kind::Space
        } else if matches!(c, b'"' | b'\'')
            || (c == b'L' && matches!(bytes.get(i + 1), Some(b'"' | b'\'')))
        {
            if c == b'L' {
                i += 1;
            }
            let quote = bytes[i];
            i += 1;
            while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                let b = bytes[i];
                i += 1;
                if b == quote {
                    break;
                }
                if b == b'\\' && i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                    i += 1;
                }
            }
            Kind::Quoted
        } else if name_start(c) {
            i += 1;
            while i < bytes.len() && name_part(bytes[i]) {
                i += 1;
            }
            Kind::Word
        } else if c.is_ascii_digit()
            || (c == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            i += 1;
            while i < bytes.len()
                && (name_part(bytes[i])
                    || bytes[i] == b'.'
                    || (matches!(bytes[i], b'+' | b'-')
                        && matches!(bytes[i - 1], b'e' | b'E' | b'p' | b'P')))
            {
                i += 1;
            }
            Kind::Number
        } else {
            let pair = bytes.get(i..i + 2);
            i += if matches!(
                pair,
                Some(b"::" | b"##" | b"<<" | b">>" | b"==" | b"!=" | b"<=" | b">=" | b"&&" | b"||")
            ) {
                2
            } else {
                1
            };
            Kind::Punct
        };
        let text = if blank {
            " ".repeat(i - start)
        } else {
            input[start..i].to_owned()
        };
        out.push(Token {
            kind,
            text,
            span: start..i,
            copied: true,
            hidden: Vec::new(),
        });
    }
    (out, comment)
}

pub(super) fn significant(tokens: &[Token]) -> impl Iterator<Item = &Token> {
    tokens.iter().filter(|t| !t.trivia())
}

pub(super) fn trimmed(tokens: &[Token]) -> &[Token] {
    let start = tokens
        .iter()
        .position(|t| !t.trivia())
        .unwrap_or(tokens.len());
    let end = tokens
        .iter()
        .rposition(|t| !t.trivia())
        .map_or(start, |i| i + 1);
    &tokens[start..end]
}

pub(super) fn joined(ts: &[Token]) -> String {
    ts.iter().map(|t| t.text.as_str()).collect()
}
