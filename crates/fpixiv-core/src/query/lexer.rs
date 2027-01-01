use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    LParen,
    RParen,
    And,
    Or,
    Not,
    Tag(String),
}

/// Tokenizes a boolean tag query string into `Token`s.
///
/// Supports:
/// - Parentheses: `(`, `)`
/// - Operators: `AND`, `OR`, `NOT`, and `-` prefix (e.g. `-ai_generated` or `-(a OR b)`)
/// - Quoted exact phrases: `"original character"`
/// - Unquoted tag terms: `landscape`, `R-18`, `1000users入り`
pub fn tokenize(input: &str) -> AppResult<Vec<Token>> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }

        match ch {
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '-' => {
                // Only treat '-' as NOT when it precedes a term or '(' (not a standalone '-')
                if i + 1 < len && !chars[i + 1].is_whitespace() && chars[i + 1] != ')' {
                    tokens.push(Token::Not);
                    i += 1;
                } else {
                    return Err(AppError::QueryParse(
                        "unexpected standalone '-' without a following tag or group".into(),
                    ));
                }
            }
            '"' => {
                i += 1;
                let start = i;
                while i < len && chars[i] != '"' {
                    i += 1;
                }
                if i >= len {
                    return Err(AppError::QueryParse("unterminated quoted tag".into()));
                }
                let phrase: String = chars[start..i].iter().collect();
                if !phrase.is_empty() {
                    tokens.push(Token::Tag(phrase));
                }
                i += 1; // consume closing '"'
            }
            _ => {
                let start = i;
                while i < len && !chars[i].is_whitespace() && chars[i] != '(' && chars[i] != ')' {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                match word.to_ascii_uppercase().as_str() {
                    "AND" => tokens.push(Token::And),
                    "OR" => tokens.push(Token::Or),
                    "NOT" => tokens.push(Token::Not),
                    _ => tokens.push(Token::Tag(word)),
                }
            }
        }
    }

    Ok(tokens)
}
