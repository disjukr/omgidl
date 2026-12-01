use super::tokens::name_start;
use super::{Kind, Processor, Source, Token, significant};
use std::ops::Range;

impl<R> Processor<R> {
    pub(super) fn condition(
        &mut self,
        source: &Source,
        args: &[Token],
        span: Range<usize>,
    ) -> bool {
        let mut input = Vec::new();
        let mut it = significant(args).peekable();
        while let Some(t) = it.next() {
            if t.text != "defined" {
                input.push(t.clone());
                continue;
            }
            let parens = it.peek().is_some_and(|p| p.text == "(");
            if parens {
                it.next();
            }
            let Some(name) = it.next().filter(|p| p.kind == Kind::Word) else {
                self.error(source, span, "defined requires a macro name");
                return false;
            };
            if parens && it.next().is_none_or(|p| p.text != ")") {
                self.error(source, span, "missing ')' after defined");
                return false;
            }
            input.push(Token {
                kind: Kind::Number,
                text: (self.defined(&name.text) as u8).to_string(),
                copied: false,
                ..t.clone()
            });
        }
        let expanded = self.expand(source, input);
        let terms: Vec<&str> = significant(&expanded).map(|t| t.text.as_str()).collect();
        let mut parser = Expression {
            terms: &terms,
            at: 0,
        };
        match parser.value(1, true, 0) {
            Ok(n) if parser.at == terms.len() => n.bits != 0,
            Ok(_) => {
                self.error(source, span, "unexpected token in preprocessing condition");
                false
            }
            Err(message) => {
                self.error(source, span, message);
                false
            }
        }
    }
}

struct Expression<'a> {
    terms: &'a [&'a str],
    at: usize,
}

impl<'a> Expression<'a> {
    fn next(&mut self) -> Option<&'a str> {
        let token = self.terms.get(self.at).copied()?;
        self.at += 1;
        Some(token)
    }
    fn value(&mut self, min: u8, evaluate: bool, depth: usize) -> Result<Integer, &'static str> {
        if depth > 96 {
            return Err("preprocessing expression nesting limit exceeded");
        }
        let token = self.next().ok_or("expected a preprocessing expression")?;
        let mut left = match token {
            "(" => {
                let n = self.value(1, evaluate, depth + 1)?;
                if self.next() != Some(")") {
                    return Err("missing ')' in preprocessing expression");
                }
                n
            }
            "!" | "~" | "-" | "+" => {
                let n = self.value(12, evaluate, depth + 1)?;
                match token {
                    "!" => Integer::boolean(n.bits == 0),
                    "~" => Integer { bits: !n.bits, ..n },
                    "-" => Integer {
                        bits: n.bits.wrapping_neg(),
                        ..n
                    },
                    _ => n,
                }
            }
            _ => number(token).ok_or("expected an integer in preprocessing expression")?,
        };
        while let Some(&op) = self.terms.get(self.at) {
            let prec = match op {
                "?" => 1,
                "||" => 2,
                "&&" => 3,
                "|" => 4,
                "^" => 5,
                "&" => 6,
                "==" | "!=" => 7,
                "<" | ">" | "<=" | ">=" => 8,
                "<<" | ">>" => 9,
                "+" | "-" => 10,
                "*" | "/" | "%" => 11,
                _ => break,
            };
            if prec < min {
                break;
            }
            self.at += 1;
            if op == "?" {
                let yes = self.value(1, evaluate && left.bits != 0, depth + 1)?;
                if self.next() != Some(":") {
                    return Err("missing ':' in preprocessing expression");
                }
                let no = self.value(1, evaluate && left.bits == 0, depth + 1)?;
                left = Integer {
                    bits: if left.bits != 0 { yes.bits } else { no.bits },
                    unsigned: yes.unsigned || no.unsigned,
                };
                continue;
            }
            let run = evaluate && !(op == "&&" && left.bits == 0 || op == "||" && left.bits != 0);
            let right = self.value(prec + 1, run, depth + 1)?;
            left = left.apply(op, right, evaluate)?;
        }
        Ok(left)
    }
}

// C++ preprocessing arithmetic uses the width of intmax_t/uintmax_t.
#[derive(Clone, Copy)]
struct Integer {
    bits: u64,
    unsigned: bool,
}

impl Integer {
    fn boolean(value: bool) -> Self {
        Self {
            bits: value as u64,
            unsigned: false,
        }
    }

    fn apply(self, op: &str, rhs: Self, evaluate: bool) -> Result<Self, &'static str> {
        let (a, b) = (self.bits, rhs.bits);
        let unsigned = self.unsigned || rhs.unsigned;
        let (sa, sb) = (a as i64, b as i64);
        let order = if unsigned { a.cmp(&b) } else { sa.cmp(&sb) };
        let bits = match op {
            "||" => return Ok(Self::boolean(a != 0 || b != 0)),
            "&&" => return Ok(Self::boolean(a != 0 && b != 0)),
            "==" => return Ok(Self::boolean(a == b)),
            "!=" => return Ok(Self::boolean(a != b)),
            "<" => return Ok(Self::boolean(order.is_lt())),
            ">" => return Ok(Self::boolean(order.is_gt())),
            "<=" => return Ok(Self::boolean(!order.is_gt())),
            ">=" => return Ok(Self::boolean(!order.is_lt())),
            "|" => a | b,
            "^" => a ^ b,
            "&" => a & b,
            "<<" | ">>" => {
                let bits = match op {
                    "<<" => a.wrapping_shl(b as u32),
                    _ if self.unsigned => a.wrapping_shr(b as u32),
                    _ => sa.wrapping_shr(b as u32) as u64,
                };
                return Ok(Self {
                    bits,
                    unsigned: self.unsigned,
                });
            }
            "+" => a.wrapping_add(b),
            "-" => a.wrapping_sub(b),
            "*" => a.wrapping_mul(b),
            "/" | "%" if !evaluate => 0,
            "/" | "%" if b == 0 => return Err("division by zero in preprocessing condition"),
            "/" if unsigned => a / b,
            "%" if unsigned => a % b,
            "/" => sa.wrapping_div(sb) as u64,
            "%" => sa.wrapping_rem(sb) as u64,
            _ => unreachable!(),
        };
        Ok(Self { bits, unsigned })
    }
}

fn number(token: &str) -> Option<Integer> {
    let char_token = token.strip_prefix('L').unwrap_or(token);
    if let Some(quoted) = char_token
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
    {
        let value = match quoted {
            "\\n" => Some(10),
            "\\r" => Some(13),
            "\\t" => Some(9),
            "\\a" => Some(7),
            "\\b" => Some(8),
            "\\f" => Some(12),
            "\\v" => Some(11),
            "\\?" => Some(63),
            _ if quoted.starts_with("\\x") => u64::from_str_radix(&quoted[2..], 16).ok(),
            _ if quoted.starts_with("\\u") && quoted.len() == 6 => {
                u64::from_str_radix(&quoted[2..], 16).ok()
            }
            _ if quoted.starts_with("\\U") && quoted.len() == 10 => {
                u64::from_str_radix(&quoted[2..], 16).ok()
            }
            _ if quoted.starts_with('\\')
                && quoted.len() <= 4
                && quoted.as_bytes()[1..]
                    .iter()
                    .all(|b| matches!(b, b'0'..=b'7')) =>
            {
                u64::from_str_radix(&quoted[1..], 8).ok()
            }
            "\\\\" => Some(92),
            "\\\"" => Some(34),
            "\\'" => Some(39),
            _ if quoted.chars().count() == 1 => Some(quoted.chars().next()? as u64),
            _ => None,
        }?;
        return Some(Integer {
            bits: value,
            unsigned: false,
        });
    }
    if name_start(*token.as_bytes().first()?) {
        return Some(Integer::boolean(token == "true"));
    }
    let digits = token.trim_end_matches(['u', 'U', 'l', 'L']);
    let suffix = token[digits.len()..].to_ascii_lowercase();
    if !matches!(
        suffix.as_str(),
        "" | "u" | "l" | "ll" | "ul" | "ull" | "lu" | "llu"
    ) {
        return None;
    }
    let token = digits;
    let (digits, radix) = if let Some(h) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        (h, 16)
    } else if token.starts_with('0') {
        (token, 8)
    } else {
        (token, 10)
    };
    let bits = u64::from_str_radix(digits, radix).ok()?;
    Some(Integer {
        bits,
        unsigned: suffix.contains('u') || bits > i64::MAX as u64,
    })
}
