use crate::error::{AppError, AppResult};
use crate::query::lexer::{tokenize, Token};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryNode {
    MatchAll,
    Tag(String),
    Not(Box<QueryNode>),
    And(Vec<QueryNode>),
    Or(Vec<QueryNode>),
}

/// Parses a boolean tag query string into a `QueryNode` AST.
///
/// Precedence (highest to lowest):
/// 1. Parentheses `( ... )` and `Tag`
/// 2. Unary `NOT` / `-`
/// 3. `AND` (explicit `AND` or implicit whitespace-separated juxtaposition)
/// 4. `OR`
pub fn parse_query(input: &str) -> AppResult<QueryNode> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return Ok(QueryNode::MatchAll);
    }
    let mut parser = Parser { tokens: &tokens, pos: 0 };
    let node = parser.parse_or()?;
    if parser.pos < parser.tokens.len() {
        return Err(AppError::QueryParse(format!(
            "unexpected token {:?}",
            parser.tokens[parser.pos]
        )));
    }
    Ok(node)
}

/// Translates positive branches of the AST into Pixiv's search API query syntax
/// (space-separated `AND`, `(a OR b)` for `OR` groups, omitting `NOT` subtrees).
pub fn extract_server_terms(node: &QueryNode) -> String {
    format_server_node(node).unwrap_or_default()
}

fn format_server_node(node: &QueryNode) -> Option<String> {
    match node {
        QueryNode::MatchAll | QueryNode::Not(_) => None,
        QueryNode::Tag(t) => {
            if t.contains(' ') {
                Some(format!("\"{t}\""))
            } else {
                Some(t.clone())
            }
        }
        QueryNode::And(children) => {
            let parts: Vec<String> = children.iter().filter_map(format_server_node).collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join(" "))
            }
        }
        QueryNode::Or(children) => {
            let parts: Vec<String> = children.iter().filter_map(format_server_node).collect();
            if parts.is_empty() {
                None
            } else if parts.len() == 1 {
                Some(parts.into_iter().next().unwrap())
            } else {
                Some(format!("({})", parts.join(" OR ")))
            }
        }
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos);
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn parse_or(&mut self) -> AppResult<QueryNode> {
        let mut items = vec![self.parse_and()?];
        while matches!(self.peek(), Some(Token::Or)) {
            self.next();
            items.push(self.parse_and()?);
        }
        if items.len() == 1 {
            Ok(items.into_iter().next().unwrap())
        } else {
            Ok(QueryNode::Or(items))
        }
    }

    fn parse_and(&mut self) -> AppResult<QueryNode> {
        let mut items = vec![self.parse_unary()?];
        loop {
            match self.peek() {
                Some(Token::And) => {
                    self.next();
                    items.push(self.parse_unary()?);
                }
                Some(Token::Not) | Some(Token::LParen) | Some(Token::Tag(_)) => {
                    // Implicit AND for space-separated terms
                    items.push(self.parse_unary()?);
                }
                _ => break,
            }
        }
        if items.len() == 1 {
            Ok(items.into_iter().next().unwrap())
        } else {
            Ok(QueryNode::And(items))
        }
    }

    fn parse_unary(&mut self) -> AppResult<QueryNode> {
        if matches!(self.peek(), Some(Token::Not)) {
            self.next();
            let inner = self.parse_unary()?;
            return Ok(QueryNode::Not(Box::new(inner)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> AppResult<QueryNode> {
        match self.next() {
            Some(Token::Tag(t)) => Ok(QueryNode::Tag(t.clone())),
            Some(Token::LParen) => {
                if matches!(self.peek(), Some(Token::RParen)) {
                    return Err(AppError::QueryParse("empty parentheses '()'".into()));
                }
                let expr = self.parse_or()?;
                match self.next() {
                    Some(Token::RParen) => Ok(expr),
                    _ => Err(AppError::QueryParse("expected closing ')'".into())),
                }
            }
            Some(other) => Err(AppError::QueryParse(format!(
                "expected tag or '(', found {other:?}"
            ))),
            None => Err(AppError::QueryParse(
                "unexpected end of query expression".into(),
            )),
        }
    }
}
