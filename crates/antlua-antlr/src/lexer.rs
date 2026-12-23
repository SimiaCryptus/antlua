use crate::ast::{CompiledGrammar, LexerAtom, LexerCommand, LexerElement, LexerRule, Quantifier};
use antlua_core::{Channel, LineIndex, ParseDiagnostic, Severity, Token};

#[derive(Debug, Clone)]
pub struct LexOutput {
    pub tokens: Vec<Token>,
    pub leading_trivia: Vec<Vec<Token>>,
    pub trailing_eof_trivia: Vec<Token>,
    pub diagnostics: Vec<ParseDiagnostic>,
}

pub fn lex(grammar: &CompiledGrammar, source: &str) -> LexOutput {
    let lines = LineIndex::new(source);
    let mut tokens = Vec::new();
    let mut leading_trivia = Vec::new();
    let mut pending_trivia = Vec::new();
    let mut diagnostics = Vec::new();

    let mut pos = 0usize;
    let mut token_start = 0usize;
    let mut more_active = false;
    let mut mode_stack = vec!["DEFAULT_MODE".to_string()];

    while pos < source.len() {
        let current_mode = mode_stack
            .last()
            .map_or("DEFAULT_MODE", String::as_str)
            .to_string();

        let mut best: Option<(usize, usize)> = None; // (rule_idx, end_pos)
        for (idx, rule) in grammar.lexer_rules.iter().enumerate() {
            if rule.is_fragment || rule.mode != current_mode {
                continue;
            }
            if let Some(end) = match_alts(grammar, &rule.alts, source, pos) {
                if end > pos {
                    match best {
                        None => best = Some((idx, end)),
                        Some((_, best_end)) if end > best_end => best = Some((idx, end)),
                        _ => {}
                    }
                }
            }
        }

        if let Some((rule_idx, end)) = best {
            let rule = &grammar.lexer_rules[rule_idx];
            if !more_active {
                token_start = pos;
            }
            pos = end;

            let mut skip = false;
            let mut more = false;
            let mut channel = Channel::Default;
            let mut token_kind = rule.name.clone();

            for cmd in &rule.commands {
                match cmd {
                    LexerCommand::Skip => skip = true,
                    LexerCommand::More => more = true,
                    LexerCommand::Channel(ch) => channel = ch.clone(),
                    LexerCommand::Type(t) => token_kind = t.clone(),
                    LexerCommand::Mode(m) => {
                        if let Some(last) = mode_stack.last_mut() {
                            *last = m.clone();
                        }
                    }
                    LexerCommand::PushMode(m) => mode_stack.push(m.clone()),
                    LexerCommand::PopMode => {
                        if mode_stack.len() > 1 {
                            mode_stack.pop();
                        }
                    }
                }
            }

            if more {
                more_active = true;
                continue;
            }
            more_active = false;

            if skip {
                continue;
            }

            let tok = Token {
                kind: token_kind,
                text: source[token_start..pos].to_string(),
                span: lines.span(source, token_start, pos),
                channel: channel.clone(),
            };

            if channel == Channel::Default {
                leading_trivia.push(std::mem::take(&mut pending_trivia));
                tokens.push(tok);
            } else {
                pending_trivia.push(tok);
            }
        } else {
            // Lexer error recovery: consume one UTF-8 scalar and report diagnostic.
            let ch = source[pos..].chars().next().unwrap();
            let next = pos + ch.len_utf8();
            diagnostics.push(ParseDiagnostic {
                severity: Severity::Error,
                message: format!("unexpected character {:?}", ch),
                span: lines.span(source, pos, next),
                rule: None,
            });
            pos = next;
            more_active = false;
        }
    }

    LexOutput {
        tokens,
        leading_trivia,
        trailing_eof_trivia: pending_trivia,
        diagnostics,
    }
}

fn match_alts(
    grammar: &CompiledGrammar,
    alts: &[Vec<LexerElement>],
    src: &str,
    pos: usize,
) -> Option<usize> {
    let mut best: Option<usize> = None;
    for alt in alts {
        if let Some(end) = match_seq(grammar, alt, src, pos) {
            best = Some(best.map_or(end, |b| b.max(end)));
        }
    }
    best
}

fn match_seq(
    grammar: &CompiledGrammar,
    elems: &[LexerElement],
    src: &str,
    pos: usize,
) -> Option<usize> {
    if elems.is_empty() {
        return Some(pos);
    }
    let first = &elems[0];
    let rest = &elems[1..];

    match first.quant {
        Quantifier::One => {
            let ends = match_atom_ends(grammar, &first.atom, src, pos);
            let mut best: Option<usize> = None;
            for e in ends {
                if let Some(final_end) = match_seq(grammar, rest, src, e) {
                    best = Some(best.map_or(final_end, |b| b.max(final_end)));
                }
            }
            best
        }
        Quantifier::Optional => {
            let mut best = match_seq(grammar, rest, src, pos);
            for e in match_atom_ends(grammar, &first.atom, src, pos) {
                if let Some(final_end) = match_seq(grammar, rest, src, e) {
                    best = Some(best.map_or(final_end, |b| b.max(final_end)));
                }
            }
            best
        }
        Quantifier::ZeroOrMore { greedy } => {
            match_repeat(grammar, &first.atom, rest, src, pos, 0, greedy)
        }
        Quantifier::OneOrMore { greedy } => {
            match_repeat(grammar, &first.atom, rest, src, pos, 1, greedy)
        }
    }
}

fn match_repeat(
    grammar: &CompiledGrammar,
    atom: &LexerAtom,
    rest: &[LexerElement],
    src: &str,
    start: usize,
    min_count: usize,
    greedy: bool,
) -> Option<usize> {
    // Collect reachable positions after k repetitions (guard against zero-width loops).
    let mut positions = vec![start];
    let mut count = 0usize;
    let mut cur = start;

    loop {
        if !greedy && count >= min_count {
            if let Some(end) = match_seq(grammar, rest, src, cur) {
                return Some(end);
            }
        }
        let nexts = match_atom_ends(grammar, atom, src, cur);
        let next = nexts.into_iter().filter(|&e| e > cur).max();
        if let Some(n) = next {
            cur = n;
            count += 1;
            positions.push(cur);
        } else {
            break;
        }
    }

    if count < min_count {
        return None;
    }

    if greedy {
        // Try longest first (standard ANTLR greedy backtracking).
        for &p in positions[min_count..].iter().rev() {
            if let Some(end) = match_seq(grammar, rest, src, p) {
                return Some(end);
            }
        }
        None
    } else {
        for &p in &positions[min_count..] {
            if let Some(end) = match_seq(grammar, rest, src, p) {
                return Some(end);
            }
        }
        None
    }
}

fn match_atom_ends(
    grammar: &CompiledGrammar,
    atom: &LexerAtom,
    src: &str,
    pos: usize,
) -> Vec<usize> {
    match atom {
        LexerAtom::Literal(lit) => {
            if src.get(pos..).is_some_and(|s| s.starts_with(lit.as_str())) {
                vec![pos + lit.len()]
            } else {
                Vec::new()
            }
        }
        LexerAtom::CharSet(cs) => {
            if let Some(ch) = src.get(pos..).and_then(|s| s.chars().next()) {
                if cs.matches(ch) {
                    return vec![pos + ch.len_utf8()];
                }
            }
            Vec::new()
        }
        LexerAtom::Wildcard => {
            if let Some(ch) = src.get(pos..).and_then(|s| s.chars().next()) {
                vec![pos + ch.len_utf8()]
            } else {
                Vec::new()
            }
        }
        LexerAtom::RuleRef(name) => {
            if let Some(&idx) = grammar.fragment_map.get(name) {
                let rule: &LexerRule = &grammar.lexer_rules[idx];
                match_alts(grammar, &rule.alts, src, pos)
                    .into_iter()
                    .collect()
            } else if let Some(rule) = grammar.lexer_rules.iter().find(|r| &r.name == name) {
                match_alts(grammar, &rule.alts, src, pos)
                    .into_iter()
                    .collect()
            } else {
                Vec::new()
            }
        }
        LexerAtom::Group(alts) => {
            let mut out = Vec::new();
            for alt in alts {
                if let Some(end) = match_seq(grammar, alt, src, pos) {
                    if !out.contains(&end) {
                        out.push(end);
                    }
                }
            }
            out
        }
        LexerAtom::Not(inner) => {
            if let Some(ch) = src.get(pos..).and_then(|s| s.chars().next()) {
                let inner_matches = !match_atom_ends(grammar, inner, src, pos).is_empty();
                if !inner_matches {
                    return vec![pos + ch.len_utf8()];
                }
            }
            Vec::new()
        }
    }
}
