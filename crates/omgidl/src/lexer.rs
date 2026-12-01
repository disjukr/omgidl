use crate::{Diagnostic, Span, Token, TokenKind};
use logos::{Lexer, Logos};

/// Table 7-6 in OMG IDL 4.2. The declaration marker `@annotation` is contextual.
pub const KEYWORDS: &[&str] = &[
    "FALSE",
    "Object",
    "TRUE",
    "ValueBase",
    "abstract",
    "alias",
    "any",
    "attribute",
    "bitfield",
    "bitmask",
    "bitset",
    "boolean",
    "case",
    "char",
    "component",
    "connector",
    "const",
    "consumes",
    "context",
    "custom",
    "default",
    "double",
    "emits",
    "enum",
    "eventtype",
    "exception",
    "factory",
    "finder",
    "fixed",
    "float",
    "getraises",
    "home",
    "import",
    "in",
    "inout",
    "int16",
    "int32",
    "int64",
    "int8",
    "interface",
    "local",
    "long",
    "manages",
    "map",
    "mirrorport",
    "module",
    "multiple",
    "native",
    "octet",
    "oneway",
    "out",
    "port",
    "porttype",
    "primarykey",
    "private",
    "provides",
    "public",
    "publishes",
    "raises",
    "readonly",
    "sequence",
    "setraises",
    "short",
    "string",
    "struct",
    "supports",
    "switch",
    "truncatable",
    "typedef",
    "typeid",
    "typename",
    "typeprefix",
    "uint16",
    "uint32",
    "uint64",
    "uint8",
    "union",
    "unsigned",
    "uses",
    "valuetype",
    "void",
    "wchar",
    "wstring",
];

#[derive(Logos, Debug)]
#[logos(skip r"[ \t\r\n\x0b\x0c]+")]
enum Raw {
    #[regex("_?[a-zA-Z][a-zA-Z0-9_]*")]
    Word,
    #[token("::")]
    Scope,
    #[regex(r"[;{}:,=+()<>\[\]|^&*/%~@-]")]
    Punctuation,
    #[regex(r"0[xX][0-9A-Fa-f]+")]
    #[regex(r"[0-9]+")]
    #[regex(r"([0-9]+\.[0-9]*|\.[0-9]+)([eE][+-]?[0-9]+)?")]
    #[regex(r"[0-9]+[eE][+-]?[0-9]+")]
    #[regex(r"([0-9]+(\.[0-9]*)?|\.[0-9]+)[dD]")]
    Number,
    #[regex(
        r"[0-9][0-9A-Za-z_]*|([0-9]+(\.[0-9]*)?|\.[0-9]+)[eE][+-]?",
        priority = 1
    )]
    InvalidNumber,
    #[token("\"", quoted)]
    #[token("L\"", quoted)]
    String,
    #[token("'", quoted)]
    #[token("L'", quoted)]
    Character,
    #[regex(r"//[^\n\r]*", allow_greedy = true)]
    LineComment,
    #[token("/*", block_comment)]
    BlockComment,
}

fn quoted(lexer: &mut Lexer<'_, Raw>) -> bool {
    let quote = lexer.slice().as_bytes()[lexer.slice().len() - 1];
    let mut escaped = false;
    for (offset, byte) in lexer.remainder().bytes().enumerate() {
        if matches!(byte, b'\r' | b'\n') {
            lexer.bump(offset);
            return false;
        }
        if !escaped && byte == quote {
            lexer.bump(offset + 1);
            return true;
        }
        escaped = !escaped && byte == b'\\';
    }
    lexer.bump(lexer.remainder().len());
    false
}

fn block_comment(lexer: &mut Lexer<'_, Raw>) -> bool {
    if let Some(end) = lexer.remainder().find("*/") {
        lexer.bump(end + 2);
        true
    } else {
        lexer.bump(lexer.remainder().len());
        false
    }
}

// Validate IDL 4.2 §7.2.6 literals without decoding the original token; the
// parser and editor still retain the spelling even when a literal is invalid.
fn literal_error(text: &str, kind: TokenKind) -> Option<&'static str> {
    let wide = text.starts_with('L');
    let content = &text[usize::from(wide) + 1..text.len() - 1];
    if kind == TokenKind::Character && content.is_empty() {
        return Some("empty character literal");
    }
    let mut chars = content.chars().peekable();
    while let Some(c) = chars.next() {
        let value = if c == '\\' {
            let escaped = chars.next()?;
            let (radix, max_digits, mut value) = match escaped {
                '0'..='7' => (8, 2, escaped.to_digit(8)),
                'x' => (16, 2, None),
                'u' if wide => (16, 4, None),
                'u' => return Some("Unicode escape requires a wide literal"),
                'a' | 'b' | 'f' | 'n' | 'r' | 't' | 'v' | '\\' | '\'' | '"' | '?' => continue,
                _ => return Some("unrecognized escape sequence"),
            };
            for _ in 0..max_digits {
                let Some(digit) = chars.peek().and_then(|c| c.to_digit(radix)) else {
                    break;
                };
                chars.next();
                value = Some(value.unwrap_or(0) * radix + digit);
            }
            let Some(value) = value else {
                return Some("escape sequence requires hexadecimal digits");
            };
            value
        } else {
            if c as u32 > 255 {
                return Some("literal character is outside ISO Latin-1");
            }
            c as u32
        };
        if kind == TokenKind::String && value == 0 {
            return Some("null character in string literal");
        }
    }
    None
}

/// Lex preprocessed source. Whitespace and comments separate tokens but do not appear in the result.
pub fn lex(source: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let mut tokens = Vec::new();
    for (raw, range) in Raw::lexer(source).spanned() {
        let text = &source[range.clone()];
        let span = Span {
            start: range.start,
            end: range.end,
        };
        let mut error = None;
        let kind = match raw {
            Ok(Raw::Word) if KEYWORDS.binary_search(&text).is_ok() => TokenKind::Keyword,
            Ok(Raw::Word) => {
                if !text.starts_with('_')
                    && KEYWORDS.iter().any(|word| word.eq_ignore_ascii_case(text))
                {
                    error = Some("identifier collides with a keyword");
                }
                TokenKind::Identifier
            }
            Ok(Raw::Number) => {
                if text.starts_with('0')
                    && text.bytes().all(|b| b.is_ascii_digit())
                    && text.contains(['8', '9'])
                {
                    error = Some("invalid digit in octal integer");
                }
                TokenKind::Number
            }
            Ok(Raw::InvalidNumber) => {
                error = Some("malformed numeric literal");
                TokenKind::Invalid
            }
            Ok(Raw::Punctuation) => TokenKind::Punctuation,
            Ok(Raw::Scope) => TokenKind::Scope,
            Ok(Raw::Character | Raw::String) => {
                let kind = if matches!(raw, Ok(Raw::Character)) {
                    TokenKind::Character
                } else {
                    TokenKind::String
                };
                error = literal_error(text, kind);
                kind
            }
            Ok(Raw::LineComment | Raw::BlockComment) => continue,
            Err(_) => {
                error = Some(if text.starts_with("/*") {
                    "unterminated block comment"
                } else if text.trim_start_matches('L').starts_with(['\'', '"']) {
                    "unterminated literal"
                } else {
                    "unexpected character"
                });
                TokenKind::Invalid
            }
        };
        if let Some(message) = error {
            diagnostics.push(Diagnostic {
                message: message.into(),
                span,
            });
        }
        tokens.push(Token { kind, span });
    }
    (tokens, diagnostics)
}
