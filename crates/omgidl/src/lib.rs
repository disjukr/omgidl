//! OMG IDL syntax and editor support. All spans are half-open UTF-8 byte offsets.

pub mod analysis;
mod ast;
mod lexer;
mod parser;
pub mod preprocessor;

pub use ast::*;
pub use lexer::{KEYWORDS, lex};
pub use parser::parse;
