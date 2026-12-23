use crate::ast::{
    Assoc, CompiledGrammar, ParserAlt, ParserAtom, ParserElement, ParserRule, Quantifier,
};
use crate::lexer::lex;
use antlua_core::{
    LineIndex, NodeId, NodeKind, ParseDiagnostic, ParseNode, ParseTree, Severity, Span, Token,
};

#[derive(Debug, Clone)]
enum RawNode {
    Rule {
        rule_name: String,
        alt_label: Option<String>,
        field_name: Option<String>,
        children: Vec<RawNode>,
        span: Span,
    },
    Token {
        token_idx: usize,
        field_name: Option<String>,
    },
    Error {
        span: Span,
    },
}

struct ParserState<'a> {
    grammar: &'a CompiledGrammar,
    source: &'a str,
    lines: LineIndex,
    tokens: Vec<Token>,
    leading_trivia: Vec<Vec<Token>>,
    trailing_eof_trivia: Vec<Token>,
    furthest_pos: usize,
    furthest_expected: Vec<String>,
}

impl<'a> ParserState<'a> {
    fn span_at(&self, token_pos: usize) -> Span {
        if let Some(tok) = self.tokens.get(token_pos) {
            tok.span
        } else {
            let end = self.source.len();
            self.lines.span(self.source, end, end)
        }
    }

    fn span_range(&self, start_tok: usize, end_tok: usize) -> Span {
        if start_tok >= end_tok {
            return self.span_at(start_tok);
        }
        let first = self.tokens[start_tok].span;
        let last = self.tokens[end_tok - 1].span;
        Span::merge(first, last)
    }

    fn note_failure(&mut self, pos: usize, expected: &str) {
        if pos > self.furthest_pos {
            self.furthest_pos = pos;
            self.furthest_expected.clear();
            self.furthest_expected.push(expected.to_string());
        } else if pos == self.furthest_pos
            && self.furthest_expected.len() < 8
            && !self.furthest_expected.iter().any(|e| e == expected)
        {
            self.furthest_expected.push(expected.to_string());
        }
    }

    fn parse_rule(
        &mut self,
        rule_idx: usize,
        pos: usize,
        min_prec: usize,
        depth: usize,
    ) -> Option<(RawNode, usize)> {
        if depth > 256 {
            return None;
        }
        let rule: ParserRule = self.grammar.parser_rules[rule_idx].clone();
        if rule.left_recursive {
            self.parse_left_rec_rule(&rule, rule_idx, pos, min_prec, depth)
        } else {
            self.parse_standard_rule(&rule, pos, depth)
        }
    }

    fn parse_standard_rule(
        &mut self,
        rule: &ParserRule,
        pos: usize,
        depth: usize,
    ) -> Option<(RawNode, usize)> {
        for alt in &rule.alts {
            if let Some((children, next_pos)) = self.parse_elements(&alt.elements, pos, depth + 1) {
                let span = self.span_range(pos, next_pos);
                return Some((
                    RawNode::Rule {
                        rule_name: rule.name.clone(),
                        alt_label: alt.label.clone(),
                        field_name: None,
                        children,
                        span,
                    },
                    next_pos,
                ));
            }
        }
        self.note_failure(pos, &rule.name);
        None
    }

    fn parse_left_rec_rule(
        &mut self,
        rule: &ParserRule,
        rule_idx: usize,
        pos: usize,
        min_prec: usize,
        depth: usize,
    ) -> Option<(RawNode, usize)> {
        let total_alts = rule.alts.len();

        // 1. Parse primary (non-left-recursive) base alternative.
        let mut lhs: Option<(RawNode, usize)> = None;
        for alt in &rule.alts {
            if is_direct_left_rec(alt, &rule.name) {
                continue;
            }
            if let Some((children, next_pos)) = self.parse_elements(&alt.elements, pos, depth + 1) {
                let span = self.span_range(pos, next_pos);
                lhs = Some((
                    RawNode::Rule {
                        rule_name: rule.name.clone(),
                        alt_label: alt.label.clone(),
                        field_name: None,
                        children,
                        span,
                    },
                    next_pos,
                ));
                break;
            }
        }
        let (mut current_node, mut current_pos) = lhs?;

        // 2. Precedence-climbing loop for left-recursive alternatives.
        loop {
            let mut extended = false;
            for (alt_idx, alt) in rule.alts.iter().enumerate() {
                if !is_direct_left_rec(alt, &rule.name) {
                    continue;
                }
                let prec = total_alts - alt_idx;
                if prec < min_prec {
                    continue;
                }
                let next_min_prec = match alt.assoc {
                    Assoc::Left => prec + 1,
                    Assoc::Right => prec,
                };
                // Apply field label of the leading recursive element to lhs if present.
                let lhs_label = alt.elements[0].label.clone();
                let tail = &alt.elements[1..];
                if let Some((tail_children, next_pos)) = self.parse_elements_with_prec(
                    tail,
                    current_pos,
                    rule_idx,
                    next_min_prec,
                    depth + 1,
                ) {
                    let mut left = current_node.clone();
                    if let Some(lbl) = lhs_label {
                        set_field_name(&mut left, lbl);
                    }
                    let mut children = Vec::with_capacity(1 + tail_children.len());
                    children.push(left);
                    children.extend(tail_children);
                    let span = self.span_range(pos, next_pos);
                    current_node = RawNode::Rule {
                        rule_name: rule.name.clone(),
                        alt_label: alt.label.clone(),
                        field_name: None,
                        children,
                        span,
                    };
                    current_pos = next_pos;
                    extended = true;
                    break;
                }
            }
            if !extended {
                break;
            }
        }

        Some((current_node, current_pos))
    }

    fn parse_elements(
        &mut self,
        elems: &[ParserElement],
        pos: usize,
        depth: usize,
    ) -> Option<(Vec<RawNode>, usize)> {
        self.parse_elements_with_prec(elems, pos, usize::MAX, 0, depth)
    }

    fn parse_elements_with_prec(
        &mut self,
        elems: &[ParserElement],
        mut pos: usize,
        prec_rule_idx: usize,
        min_prec: usize,
        depth: usize,
    ) -> Option<(Vec<RawNode>, usize)> {
        let mut out = Vec::new();
        for (idx, el) in elems.iter().enumerate() {
            let is_last = idx + 1 == elems.len();
            let elem_min_prec = if is_last { min_prec } else { 0 };
            match el.quant {
                Quantifier::One => {
                    let (mut nodes, next) =
                        self.parse_atom(&el.atom, pos, prec_rule_idx, elem_min_prec, depth)?;
                    apply_label(&mut nodes, &el.label);
                    out.extend(nodes);
                    pos = next;
                }
                Quantifier::Optional => {
                    if let Some((mut nodes, next)) =
                        self.parse_atom(&el.atom, pos, prec_rule_idx, elem_min_prec, depth)
                    {
                        apply_label(&mut nodes, &el.label);
                        out.extend(nodes);
                        pos = next;
                    }
                }
                Quantifier::ZeroOrMore { .. } => {
                    while let Some((mut nodes, next)) =
                        self.parse_atom(&el.atom, pos, prec_rule_idx, 0, depth)
                    {
                        if next == pos {
                            break;
                        }
                        apply_label(&mut nodes, &el.label);
                        out.extend(nodes);
                        pos = next;
                    }
                }
                Quantifier::OneOrMore { .. } => {
                    let (mut first, next) =
                        self.parse_atom(&el.atom, pos, prec_rule_idx, 0, depth)?;
                    apply_label(&mut first, &el.label);
                    out.extend(first);
                    pos = next;
                    while let Some((mut nodes, next)) =
                        self.parse_atom(&el.atom, pos, prec_rule_idx, 0, depth)
                    {
                        if next == pos {
                            break;
                        }
                        apply_label(&mut nodes, &el.label);
                        out.extend(nodes);
                        pos = next;
                    }
                }
            }
        }
        Some((out, pos))
    }

    fn parse_atom(
        &mut self,
        atom: &ParserAtom,
        pos: usize,
        prec_rule_idx: usize,
        min_prec: usize,
        depth: usize,
    ) -> Option<(Vec<RawNode>, usize)> {
        match atom {
            ParserAtom::RuleRef(name) => {
                let &idx = self.grammar.parser_rule_map.get(name)?;
                let use_prec = if idx == prec_rule_idx { min_prec } else { 0 };
                let (node, next) = self.parse_rule(idx, pos, use_prec, depth + 1)?;
                Some((vec![node], next))
            }
            ParserAtom::TokenRef(name) => {
                if name == "EOF" {
                    if pos == self.tokens.len() {
                        return Some((Vec::new(), pos));
                    }
                    self.note_failure(pos, "EOF");
                    return None;
                }
                let tok = self.tokens.get(pos)?;
                if tok.kind == *name {
                    Some((
                        vec![RawNode::Token {
                            token_idx: pos,
                            field_name: None,
                        }],
                        pos + 1,
                    ))
                } else {
                    self.note_failure(pos, name);
                    None
                }
            }
            ParserAtom::Literal(lit) => {
                let tok = self.tokens.get(pos)?;
                let matches = tok.text == *lit
                    || self
                        .grammar
                        .literal_to_token
                        .get(lit)
                        .is_some_and(|t| t == &tok.kind);
                if matches {
                    Some((
                        vec![RawNode::Token {
                            token_idx: pos,
                            field_name: None,
                        }],
                        pos + 1,
                    ))
                } else {
                    self.note_failure(pos, &format!("'{lit}'"));
                    None
                }
            }
            ParserAtom::Wildcard => {
                if pos < self.tokens.len() {
                    Some((
                        vec![RawNode::Token {
                            token_idx: pos,
                            field_name: None,
                        }],
                        pos + 1,
                    ))
                } else {
                    self.note_failure(pos, "any token");
                    None
                }
            }
            ParserAtom::Group(alts) => {
                for alt in alts {
                    if let Some((nodes, next)) = self.parse_elements(&alt.elements, pos, depth + 1)
                    {
                        return Some((nodes, next));
                    }
                }
                None
            }
            ParserAtom::Not(inner) => {
                if pos >= self.tokens.len() {
                    return None;
                }
                if self
                    .parse_atom(inner, pos, usize::MAX, 0, depth + 1)
                    .is_some()
                {
                    return None;
                }
                Some((
                    vec![RawNode::Token {
                        token_idx: pos,
                        field_name: None,
                    }],
                    pos + 1,
                ))
            }
        }
    }

    fn materialize(
        &self,
        raw: RawNode,
        parent: Option<NodeId>,
        out: &mut Vec<ParseNode>,
    ) -> NodeId {
        let id = out.len() as NodeId;
        match raw {
            RawNode::Rule {
                rule_name,
                alt_label,
                field_name,
                children,
                span,
            } => {
                let type_name = alt_label.clone().unwrap_or_else(|| rule_name.clone());
                out.push(ParseNode {
                    id,
                    kind: NodeKind::Rule {
                        rule_name,
                        alt_label,
                    },
                    type_name,
                    field_name,
                    parent,
                    children: Vec::new(),
                    span,
                    leading_trivia: Vec::new(),
                    trailing_trivia: Vec::new(),
                });
                let child_ids: Vec<NodeId> = children
                    .into_iter()
                    .map(|c| self.materialize(c, Some(id), out))
                    .collect();
                out[id as usize].children = child_ids;
                id
            }
            RawNode::Token {
                token_idx,
                field_name,
            } => {
                let tok = &self.tokens[token_idx];
                let leading = self
                    .leading_trivia
                    .get(token_idx)
                    .cloned()
                    .unwrap_or_default();
                let trailing = if token_idx + 1 == self.tokens.len() {
                    self.trailing_eof_trivia.clone()
                } else {
                    Vec::new()
                };
                out.push(ParseNode {
                    id,
                    kind: NodeKind::Token {
                        token_name: tok.kind.clone(),
                    },
                    type_name: tok.kind.clone(),
                    field_name,
                    parent,
                    children: Vec::new(),
                    span: tok.span,
                    leading_trivia: leading,
                    trailing_trivia: trailing,
                });
                id
            }
            RawNode::Error { span } => {
                out.push(ParseNode {
                    id,
                    kind: NodeKind::Error,
                    type_name: "ERROR".to_string(),
                    field_name: None,
                    parent,
                    children: Vec::new(),
                    span,
                    leading_trivia: Vec::new(),
                    trailing_trivia: Vec::new(),
                });
                id
            }
        }
    }
}

fn is_direct_left_rec(alt: &ParserAlt, rule_name: &str) -> bool {
    alt.elements.first().is_some_and(|el| {
        matches!(&el.atom, ParserAtom::RuleRef(r) if r == rule_name) && el.quant == Quantifier::One
    })
}

fn set_field_name(node: &mut RawNode, label: String) {
    match node {
        RawNode::Rule { field_name, .. } | RawNode::Token { field_name, .. } => {
            *field_name = Some(label);
        }
        RawNode::Error { .. } => {}
    }
}

fn apply_label(nodes: &mut [RawNode], label: &Option<String>) {
    if let Some(lbl) = label {
        for n in nodes.iter_mut() {
            set_field_name(n, lbl.clone());
        }
    }
}

pub fn parse_input(grammar: &CompiledGrammar, source: &str, start_rule: Option<&str>) -> ParseTree {
    let lex_out = lex(grammar, source);
    let mut diagnostics = lex_out.diagnostics;
    let lines = LineIndex::new(source);

    let chosen_rule = start_rule
        .map(ToString::to_string)
        .or_else(|| grammar.entry_rule.clone())
        .unwrap_or_default();

    let mut state = ParserState {
        grammar,
        source,
        lines: lines.clone(),
        tokens: lex_out.tokens,
        leading_trivia: lex_out.leading_trivia,
        trailing_eof_trivia: lex_out.trailing_eof_trivia,
        furthest_pos: 0,
        furthest_expected: Vec::new(),
    };

    let raw_root = if let Some(&rule_idx) = grammar.parser_rule_map.get(&chosen_rule) {
        match state.parse_rule(rule_idx, 0, 0, 0) {
            Some((mut root_node, next_pos)) => {
                if next_pos < state.tokens.len() {
                    let span = state.span_range(next_pos, state.tokens.len());
                    diagnostics.push(ParseDiagnostic {
                        severity: Severity::Error,
                        message: format!(
                            "unexpected trailing token {:?} (expected EOF)",
                            state.tokens[next_pos].text
                        ),
                        span,
                        rule: Some(chosen_rule.clone()),
                    });
                    if let RawNode::Rule { children, .. } = &mut root_node {
                        children.push(RawNode::Error { span });
                    }
                }
                root_node
            }
            None => {
                let err_span = state.span_at(state.furthest_pos);
                let found = state
                    .tokens
                    .get(state.furthest_pos)
                    .map_or("EOF".to_string(), |t| format!("{:?} ({})", t.text, t.kind));
                let expected = if state.furthest_expected.is_empty() {
                    chosen_rule.clone()
                } else {
                    state.furthest_expected.join(", ")
                };
                diagnostics.push(ParseDiagnostic {
                    severity: Severity::Error,
                    message: format!("syntax error: unexpected {found}; expected {expected}"),
                    span: err_span,
                    rule: Some(chosen_rule.clone()),
                });
                RawNode::Rule {
                    rule_name: chosen_rule.clone(),
                    alt_label: None,
                    field_name: None,
                    children: vec![RawNode::Error { span: err_span }],
                    span: lines.span(source, 0, source.len()),
                }
            }
        }
    } else {
        let span = lines.span(source, 0, source.len());
        diagnostics.push(ParseDiagnostic {
            severity: Severity::Error,
            message: format!("start rule {chosen_rule:?} not found in grammar"),
            span,
            rule: Some(chosen_rule.clone()),
        });
        RawNode::Error { span }
    };

    let mut nodes = Vec::new();
    let root = state.materialize(raw_root, None, &mut nodes);

    ParseTree {
        source: source.to_string(),
        grammar_name: grammar.name.clone(),
        start_rule: chosen_rule,
        root,
        nodes,
        diagnostics,
    }
}
