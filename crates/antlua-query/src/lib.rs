use antlua_core::{NodeId, NodeKind, ParseNode, ParseTree, QueryMatch};
use regex::Regex;
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum QueryError {
    #[error("query syntax error at offset {pos}: {message}")]
    Syntax { pos: usize, message: String },
    #[error("invalid regex in predicate: {0}")]
    Regex(#[from] regex::Error),
}

#[derive(Debug, Clone)]
enum Predicate {
    Eq {
        capture: String,
        value: String,
        negated: bool,
    },
    Match {
        capture: String,
        regex: Regex,
        negated: bool,
    },
    HasChild {
        capture: String,
        child_type: String,
    },
}

#[derive(Debug, Clone)]
struct NodePattern {
    field: Option<String>,
    type_filter: Option<String>, // None = wildcard '_'
    children: Vec<NodePattern>,
    predicates: Vec<Predicate>,
    capture: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CompiledQuery {
    root: NodePattern,
}

impl CompiledQuery {
    pub fn compile(pattern: &str) -> Result<Self, QueryError> {
        let mut p = QueryParser::new(pattern);
        let root = p.parse_pattern(None)?;
        p.skip_ws();
        if !p.eof() {
            return Err(QueryError::Syntax {
                pos: p.pos,
                message: format!("unexpected trailing characters {:?}", &pattern[p.pos..]),
            });
        }
        Ok(Self { root })
    }

    #[must_use]
    pub fn matches(&self, tree: &ParseTree) -> Vec<QueryMatch> {
        let mut out = Vec::new();
        for node in &tree.nodes {
            let mut captures = BTreeMap::new();
            if match_node(tree, node.id, &self.root, &mut captures) {
                out.push(QueryMatch {
                    root: node.id,
                    captures,
                });
            }
        }
        out
    }
}

pub fn query_tree(tree: &ParseTree, pattern: &str) -> Result<Vec<QueryMatch>, QueryError> {
    let compiled = CompiledQuery::compile(pattern)?;
    Ok(compiled.matches(tree))
}

fn node_matches_type(node: &ParseNode, filter: &str) -> bool {
    if filter == "_" {
        return true;
    }
    if node.type_name == filter {
        return true;
    }
    if let NodeKind::Rule {
        rule_name,
        alt_label,
    } = &node.kind
    {
        if rule_name == filter {
            return true;
        }
        if let Some(alt) = alt_label {
            if alt == filter {
                return true;
            }
            if let Some((r, a)) = filter.split_once('#') {
                if r == rule_name && a == alt {
                    return true;
                }
            }
        }
    }
    false
}

fn match_node(
    tree: &ParseTree,
    node_id: NodeId,
    pat: &NodePattern,
    captures: &mut BTreeMap<String, NodeId>,
) -> bool {
    let Some(node) = tree.node(node_id) else {
        return false;
    };
    if let Some(req_field) = &pat.field {
        if node.field_name.as_deref() != Some(req_field.as_str()) {
            return false;
        }
    }
    if let Some(tf) = &pat.type_filter {
        if !node_matches_type(node, tf) {
            return false;
        }
    }

    // Match child sub-patterns in order (subsequence matching across children).
    let mut child_cursor = 0usize;
    for child_pat in &pat.children {
        let mut matched_idx = None;
        for (idx, &cid) in node.children.iter().enumerate().skip(child_cursor) {
            let mut sub_caps = captures.clone();
            if match_node(tree, cid, child_pat, &mut sub_caps) {
                *captures = sub_caps;
                matched_idx = Some(idx);
                break;
            }
        }
        if let Some(idx) = matched_idx {
            child_cursor = idx + 1;
        } else {
            return false;
        }
    }

    if let Some(cap) = &pat.capture {
        captures.insert(cap.clone(), node_id);
    }

    // Evaluate predicates on captured nodes.
    for pred in &pat.predicates {
        if !eval_predicate(tree, pred, captures) {
            return false;
        }
    }

    true
}

fn eval_predicate(tree: &ParseTree, pred: &Predicate, captures: &BTreeMap<String, NodeId>) -> bool {
    match pred {
        Predicate::Eq {
            capture,
            value,
            negated,
        } => {
            let Some(&nid) = captures.get(capture) else {
                return false;
            };
            let eq = tree.text(nid) == value;
            if *negated {
                !eq
            } else {
                eq
            }
        }
        Predicate::Match {
            capture,
            regex,
            negated,
        } => {
            let Some(&nid) = captures.get(capture) else {
                return false;
            };
            let matched = regex.is_match(tree.text(nid));
            if *negated {
                !matched
            } else {
                matched
            }
        }
        Predicate::HasChild {
            capture,
            child_type,
        } => {
            let Some(&nid) = captures.get(capture) else {
                return false;
            };
            let Some(node) = tree.node(nid) else {
                return false;
            };
            node.children
                .iter()
                .filter_map(|&cid| tree.node(cid))
                .any(|c| node_matches_type(c, child_type))
        }
    }
}

struct QueryParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> QueryParser<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn peek(&self) -> Option<char> {
        self.src.get(self.pos..)?.chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.bump();
            } else if c == ';' {
                while let Some(ch) = self.bump() {
                    if ch == '\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn err(&self, msg: impl Into<String>) -> QueryError {
        QueryError::Syntax {
            pos: self.pos,
            message: msg.into(),
        }
    }

    fn parse_ident(&mut self) -> Result<String, QueryError> {
        self.skip_ws();
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '#' | '?') {
                self.bump();
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(self.err("expected identifier"));
        }
        Ok(self.src[start..self.pos].to_string())
    }

    fn parse_string(&mut self) -> Result<String, QueryError> {
        self.skip_ws();
        if self.bump() != Some('"') {
            return Err(self.err("expected '\"'"));
        }
        let mut out = String::new();
        while let Some(c) = self.bump() {
            if c == '"' {
                return Ok(out);
            }
            if c == '\\' {
                let esc = self.bump().ok_or_else(|| self.err("unterminated escape"))?;
                match esc {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    other => out.push(other),
                }
            } else {
                out.push(c);
            }
        }
        Err(self.err("unterminated string literal"))
    }

    fn parse_optional_capture(&mut self) -> Result<Option<String>, QueryError> {
        self.skip_ws();
        if self.peek() == Some('@') {
            self.bump();
            Ok(Some(self.parse_ident()?))
        } else {
            Ok(None)
        }
    }

    fn parse_pattern(&mut self, field: Option<String>) -> Result<NodePattern, QueryError> {
        self.skip_ws();
        match self.peek() {
            Some('_') => {
                self.bump();
                let capture = self.parse_optional_capture()?;
                Ok(NodePattern {
                    field,
                    type_filter: None,
                    children: Vec::new(),
                    predicates: Vec::new(),
                    capture,
                })
            }
            Some('(') => {
                self.bump();
                self.skip_ws();
                let type_name = self.parse_ident()?;
                let type_filter = if type_name == "_" {
                    None
                } else {
                    Some(type_name)
                };

                let mut children = Vec::new();
                let mut predicates = Vec::new();

                loop {
                    self.skip_ws();
                    match self.peek() {
                        Some(')') => {
                            self.bump();
                            break;
                        }
                        None => return Err(self.err("unterminated '(' in query")),
                        Some('(') => {
                            // Could be predicate `(#eq? ...)` or nested child pattern
                            let saved = self.pos;
                            self.bump();
                            self.skip_ws();
                            if self.peek() == Some('#') {
                                predicates.push(self.parse_predicate()?);
                            } else {
                                self.pos = saved;
                                children.push(self.parse_pattern(None)?);
                            }
                        }
                        Some('_') => {
                            children.push(self.parse_pattern(None)?);
                        }
                        Some(_) => {
                            // Expect `field: pattern`
                            let fld = self.parse_ident()?;
                            self.skip_ws();
                            if self.bump() != Some(':') {
                                return Err(self.err(format!("expected ':' after field '{fld}'")));
                            }
                            children.push(self.parse_pattern(Some(fld))?);
                        }
                    }
                }

                let capture = self.parse_optional_capture()?;
                Ok(NodePattern {
                    field,
                    type_filter,
                    children,
                    predicates,
                    capture,
                })
            }
            Some(c) => Err(self.err(format!("unexpected character '{c}' in query"))),
            None => Err(self.err("unexpected EOF in query")),
        }
    }

    fn parse_predicate(&mut self) -> Result<Predicate, QueryError> {
        let name = self.parse_ident()?;
        self.skip_ws();
        if self.bump() != Some('@') {
            return Err(self.err("expected @capture in predicate"));
        }
        let capture = self.parse_ident()?;
        let val = self.parse_string()?;
        self.skip_ws();
        if self.bump() != Some(')') {
            return Err(self.err("expected ')' closing predicate"));
        }
        match name.as_str() {
            "#eq?" => Ok(Predicate::Eq {
                capture,
                value: val,
                negated: false,
            }),
            "#not-eq?" => Ok(Predicate::Eq {
                capture,
                value: val,
                negated: true,
            }),
            "#match?" => Ok(Predicate::Match {
                capture,
                regex: Regex::new(&val)?,
                negated: false,
            }),
            "#not-match?" => Ok(Predicate::Match {
                capture,
                regex: Regex::new(&val)?,
                negated: true,
            }),
            "#has-child?" => Ok(Predicate::HasChild {
                capture,
                child_type: val,
            }),
            other => Err(self.err(format!("unknown predicate '{other}'"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use antlua_antlr::{get_builtin, parse};

    #[test]
    fn matches_fields_captures_and_predicates() {
        let ex = get_builtin("minijs").unwrap();
        let tree = parse(&ex.grammar, &ex.sample_input, Some(&ex.start_rule)).unwrap();
        let hits = query_tree(
            &tree,
            r#"(callExpr callee: (ID) @fn args: (argList) @args (#eq? @fn "legacyFetch"))"#,
        )
        .unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(tree.text(hits[0].captures["fn"]), "legacyFetch");
    }
}
