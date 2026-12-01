use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TokenKind {
    Identifier,
    Keyword,
    Scope,
    Number,
    String,
    Character,
    Punctuation,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// A declaration and its lexical scope. Escaped names use their canonical spelling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    pub kind: String,
    pub name: String,
    pub scope: Vec<String>,
    pub name_span: Span,
    pub forward: bool,
    /// Interior of the lexical scope, from after its opener to before its closer.
    /// A caret may sit at either endpoint, including EOF in an incomplete file.
    pub body_span: Option<Span>,
    /// Scoped-name references in inheritance and supports clauses, in source order.
    pub bases: Vec<Span>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyntaxKind {
    Declaration,
    Type,
    ScopedName,
    Declarator,
    Parameters,
    Annotation,
    Literal,
    UnaryExpression,
    BinaryExpression,
    ParenthesizedExpression,
    Error,
}

/// Children index the same syntax arena as their parent. Leaves reference the source via their span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntaxNode {
    pub kind: SyntaxKind,
    pub span: Span,
    pub children: Vec<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Parsed {
    pub tokens: Vec<Token>,
    pub syntax: Vec<SyntaxNode>,
    pub roots: Vec<usize>,
    pub symbols: Vec<Symbol>,
    pub diagnostics: Vec<Diagnostic>,
}
