use crate::ast::{
    Assoc, CharRange, CharSet, CompiledGrammar, GrammarKind, LexerAtom, LexerCommand, LexerElement,
    LexerRule, ParserAlt, ParserAtom, ParserElement, ParserRule, Quantifier,
};
use antlua_core::{Channel, LineIndex, PortabilityWarning};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GrammarError {
    #[error("grammar syntax error at {line}:{col}: {message}")]
    Syntax {
        line: u32,
        col: u32,
        message: String,
    },
    #[error("grammar has no parser rules")]
    NoParserRules,
}

struct G4Scanner<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    lines: LineIndex,
    warnings: Vec<PortabilityWarning>,
    current_rule: Option<String>,
}

impl<'a> G4Scanner<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            lines: LineIndex::new(src),
            warnings: Vec::new(),
            current_rule: None,
        }
    }

    fn err(&self, message: impl Into<String>) -> GrammarError {
        let (line, col) = self.lines.line_col(self.src, self.pos);
        GrammarError::Syntax {
            line,
            col,
            message: message.into(),
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<char> {
        self.src.get(self.pos..)?.chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn starts_with(&self, s: &str) -> bool {
        self.src
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(s))
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(ch) = self.peek() {
                if ch.is_whitespace() {
                    self.bump();
                } else {
                    break;
                }
            }
            if self.starts_with("//") {
                while let Some(ch) = self.bump() {
                    if ch == '\n' {
                        break;
                    }
                }
                continue;
            }
            if self.starts_with("/*") {
                self.pos += 2;
                while !self.eof() && !self.starts_with("*/") {
                    self.bump();
                }
                if self.starts_with("*/") {
                    self.pos += 2;
                }
                continue;
            }
            break;
        }
    }

    fn expect_char(&mut self, expected: char) -> Result<(), GrammarError> {
        self.skip_ws_and_comments();
        match self.peek() {
            Some(c) if c == expected => {
                self.bump();
                Ok(())
            }
            Some(c) => Err(self.err(format!("expected '{expected}', found '{c}'"))),
            None => Err(self.err(format!("expected '{expected}', found EOF"))),
        }
    }

    fn eat_char(&mut self, expected: char) -> bool {
        self.skip_ws_and_comments();
        if self.peek() == Some(expected) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn parse_ident(&mut self) -> Result<String, GrammarError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        match self.peek() {
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                self.bump();
            }
            _ => return Err(self.err("expected identifier")),
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                self.bump();
            } else {
                break;
            }
        }
        Ok(self.src[start..self.pos].to_string())
    }

    fn peek_ident(&mut self) -> Option<String> {
        self.skip_ws_and_comments();
        let saved = self.pos;
        let res = self.parse_ident().ok();
        self.pos = saved;
        res
    }

    fn parse_string_literal(&mut self) -> Result<String, GrammarError> {
        self.skip_ws_and_comments();
        self.expect_char('\'')?;
        let mut out = String::new();
        while let Some(ch) = self.bump() {
            if ch == '\'' {
                return Ok(out);
            }
            if ch == '\\' {
                let esc = self
                    .bump()
                    .ok_or_else(|| self.err("unterminated escape sequence"))?;
                match esc {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    '\\' => out.push('\\'),
                    '\'' => out.push('\''),
                    '"' => out.push('"'),
                    'u' => {
                        let code = self.parse_unicode_escape()?;
                        out.push(code);
                    }
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
        Err(self.err("unterminated string literal"))
    }

    fn parse_unicode_escape(&mut self) -> Result<char, GrammarError> {
        let hex_str = if self.peek() == Some('{') {
            self.bump();
            let start = self.pos;
            while let Some(c) = self.peek() {
                if c == '}' {
                    break;
                }
                self.bump();
            }
            let s = &self.src[start..self.pos];
            self.expect_char('}')?;
            s.to_string()
        } else {
            let mut s = String::new();
            for _ in 0..4 {
                if let Some(c) = self.bump() {
                    s.push(c);
                }
            }
            s
        };
        let val = u32::from_str_radix(&hex_str, 16)
            .map_err(|_| self.err(format!("invalid unicode escape \\u{hex_str}")))?;
        char::from_u32(val).ok_or_else(|| self.err(format!("invalid unicode scalar U+{val:X}")))
    }

    fn parse_char_set(&mut self) -> Result<CharSet, GrammarError> {
        self.skip_ws_and_comments();
        self.expect_char('[')?;
        let mut ranges = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == ']' {
                self.bump();
                return Ok(CharSet {
                    negated: false,
                    ranges,
                });
            }
            let start_ch = self.parse_charset_char()?;
            if self.peek() == Some('-') {
                let saved = self.pos;
                self.bump();
                if self.peek() != Some(']') && !self.eof() {
                    let end_ch = self.parse_charset_char()?;
                    ranges.push(CharRange {
                        start: start_ch,
                        end: end_ch,
                    });
                    continue;
                }
                self.pos = saved;
            }
            ranges.push(CharRange {
                start: start_ch,
                end: start_ch,
            });
        }
        Err(self.err("unterminated character class [...]"))
    }

    fn parse_charset_char(&mut self) -> Result<char, GrammarError> {
        let ch = self
            .bump()
            .ok_or_else(|| self.err("unexpected EOF in character class"))?;
        if ch != '\\' {
            return Ok(ch);
        }
        let esc = self
            .bump()
            .ok_or_else(|| self.err("unterminated escape in character class"))?;
        Ok(match esc {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'f' => '\u{000C}',
            'b' => '\u{0008}',
            '\\' => '\\',
            '-' => '-',
            ']' => ']',
            '[' => '[',
            '\'' => '\'',
            '"' => '"',
            'u' => self.parse_unicode_escape()?,
            other => other,
        })
    }

    fn skip_braced_block(&mut self, warn_kind: Option<&str>) -> Result<(), GrammarError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        self.expect_char('{')?;
        let mut depth = 1usize;
        while let Some(ch) = self.bump() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(kind) = warn_kind {
                            let span = self.lines.span(self.src, start, self.pos);
                            self.warnings.push(PortabilityWarning {
                                message: format!(
                                    "Ignored target-specific {kind} block in target-neutral mode"
                                ),
                                span,
                                rule: self.current_rule.clone(),
                            });
                        }
                        return Ok(());
                    }
                }
                '\'' | '"' => {
                    let quote = ch;
                    while let Some(c) = self.bump() {
                        if c == '\\' {
                            self.bump();
                        } else if c == quote {
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        Err(self.err("unterminated '{ ... }' block"))
    }

    fn skip_bracket_block(&mut self) -> Result<(), GrammarError> {
        self.skip_ws_and_comments();
        self.expect_char('[')?;
        let mut depth = 1usize;
        while let Some(ch) = self.bump() {
            match ch {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
        Err(self.err("unterminated '[ ... ]' block"))
    }

    fn parse_quantifier(&mut self) -> Quantifier {
        self.skip_ws_and_comments();
        match self.peek() {
            Some('?') => {
                self.bump();
                if self.peek() == Some('?') {
                    self.bump();
                }
                Quantifier::Optional
            }
            Some('*') => {
                self.bump();
                let greedy = if self.peek() == Some('?') {
                    self.bump();
                    false
                } else {
                    true
                };
                Quantifier::ZeroOrMore { greedy }
            }
            Some('+') => {
                self.bump();
                let greedy = if self.peek() == Some('?') {
                    self.bump();
                    false
                } else {
                    true
                };
                Quantifier::OneOrMore { greedy }
            }
            _ => Quantifier::One,
        }
    }

    fn parse_element_options(&mut self) -> Result<Option<Assoc>, GrammarError> {
        self.skip_ws_and_comments();
        if !self.eat_char('<') {
            return Ok(None);
        }
        let mut assoc = None;
        let start = self.pos;
        while let Some(c) = self.bump() {
            if c == '>' {
                let inner = &self.src[start..self.pos - 1];
                if inner.contains("assoc") && inner.contains("right") {
                    assoc = Some(Assoc::Right);
                } else if inner.contains("assoc") && inner.contains("left") {
                    assoc = Some(Assoc::Left);
                }
                return Ok(assoc);
            }
        }
        Err(self.err("unterminated '<...>' element option"))
    }

    fn parse_grammar(mut self) -> Result<CompiledGrammar, GrammarError> {
        self.skip_ws_and_comments();
        let first = self.parse_ident()?;
        let (kind, name) = match first.as_str() {
            "grammar" => (GrammarKind::Combined, self.parse_ident()?),
            "lexer" => {
                let kw = self.parse_ident()?;
                if kw != "grammar" {
                    return Err(self.err(format!("expected 'grammar' after 'lexer', found '{kw}'")));
                }
                (GrammarKind::Lexer, self.parse_ident()?)
            }
            "parser" => {
                let kw = self.parse_ident()?;
                if kw != "grammar" {
                    return Err(
                        self.err(format!("expected 'grammar' after 'parser', found '{kw}'"))
                    );
                }
                (GrammarKind::Parser, self.parse_ident()?)
            }
            other => {
                return Err(self.err(format!(
                    "expected 'grammar', 'lexer grammar', or 'parser grammar', found '{other}'"
                )));
            }
        };
        self.expect_char(';')?;

        let mut parser_rules = Vec::new();
        let mut lexer_rules = Vec::new();
        let mut modes = vec!["DEFAULT_MODE".to_string()];
        let mut current_mode = "DEFAULT_MODE".to_string();

        loop {
            self.skip_ws_and_comments();
            if self.eof() {
                break;
            }
            // Skip @header, @members, @lexer::members, etc.
            if self.peek() == Some('@') {
                self.bump();
                let _ = self.parse_ident()?;
                if self.starts_with("::") {
                    self.pos += 2;
                    let _ = self.parse_ident()?;
                }
                self.skip_braced_block(Some("@action"))?;
                continue;
            }

            let saved = self.pos;
            let kw = self.parse_ident()?;
            match kw.as_str() {
                "options" | "tokens" | "channels" => {
                    self.skip_braced_block(None)?;
                    continue;
                }
                "import" => {
                    while !self.eof() && self.bump() != Some(';') {}
                    continue;
                }
                "mode" => {
                    let mode_name = self.parse_ident()?;
                    self.expect_char(';')?;
                    if !modes.contains(&mode_name) {
                        modes.push(mode_name.clone());
                    }
                    current_mode = mode_name;
                    continue;
                }
                "fragment" => {
                    let rule = self.parse_lexer_rule(true, &current_mode)?;
                    lexer_rules.push(rule);
                    continue;
                }
                _ => {
                    self.pos = saved;
                }
            }

            // Decide lexer vs parser rule by first character case (ANTLR4 convention).
            let rule_start = self.pos;
            let rule_name = self.parse_ident()?;
            self.current_rule = Some(rule_name.clone());
            let is_lexer = rule_name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_uppercase());
            self.pos = rule_start;

            if is_lexer {
                let rule = self.parse_lexer_rule(false, &current_mode)?;
                lexer_rules.push(rule);
            } else {
                let rule = self.parse_parser_rule()?;
                parser_rules.push(rule);
            }
            self.current_rule = None;
        }

        Ok(finalize_grammar(
            name,
            kind,
            parser_rules,
            lexer_rules,
            modes,
            self.warnings,
        ))
    }

    fn parse_lexer_rule(
        &mut self,
        is_fragment: bool,
        mode: &str,
    ) -> Result<LexerRule, GrammarError> {
        let start = self.pos;
        let name = self.parse_ident()?;
        self.current_rule = Some(name.clone());
        self.expect_char(':')?;

        let mut alts = Vec::new();
        let mut commands = Vec::new();
        loop {
            let mut elems = Vec::new();
            loop {
                self.skip_ws_and_comments();
                match self.peek() {
                    None | Some('|') | Some(';') => break,
                    Some('-') if self.starts_with("->") => {
                        self.pos += 2;
                        commands.extend(self.parse_lexer_commands()?);
                        break;
                    }
                    Some('{') => {
                        self.skip_braced_block(Some("lexer action/predicate"))?;
                        let _ = self.eat_char('?');
                        continue;
                    }
                    _ => {
                        elems.push(self.parse_lexer_element()?);
                    }
                }
            }
            alts.push(elems);
            if !self.eat_char('|') {
                break;
            }
        }
        self.expect_char(';')?;
        let span = self.lines.span(self.src, start, self.pos);

        let literal_value = if alts.len() == 1 && alts[0].len() == 1 {
            if let (LexerAtom::Literal(lit), Quantifier::One) = (&alts[0][0].atom, alts[0][0].quant)
            {
                Some(lit.clone())
            } else {
                None
            }
        } else {
            None
        };

        Ok(LexerRule {
            name,
            is_fragment,
            mode: mode.to_string(),
            alts,
            commands,
            literal_value,
            span,
        })
    }

    fn parse_lexer_commands(&mut self) -> Result<Vec<LexerCommand>, GrammarError> {
        let mut cmds = Vec::new();
        loop {
            let cmd = self.parse_ident()?;
            let arg = if self.eat_char('(') {
                let a = self.parse_ident()?;
                self.expect_char(')')?;
                Some(a)
            } else {
                None
            };
            match cmd.as_str() {
                "skip" => cmds.push(LexerCommand::Skip),
                "more" => cmds.push(LexerCommand::More),
                "popMode" => cmds.push(LexerCommand::PopMode),
                "channel" => {
                    let ch = match arg.as_deref() {
                        Some("HIDDEN") | Some("1") => Channel::Hidden,
                        Some("DEFAULT_TOKEN_CHANNEL") | Some("0") | None => Channel::Default,
                        Some(other) => Channel::Custom(other.to_string()),
                    };
                    cmds.push(LexerCommand::Channel(ch));
                }
                "type" => {
                    if let Some(t) = arg {
                        cmds.push(LexerCommand::Type(t));
                    }
                }
                "mode" => {
                    if let Some(m) = arg {
                        cmds.push(LexerCommand::Mode(m));
                    }
                }
                "pushMode" => {
                    if let Some(m) = arg {
                        cmds.push(LexerCommand::PushMode(m));
                    }
                }
                _ => {}
            }
            if !self.eat_char(',') {
                break;
            }
        }
        Ok(cmds)
    }

    fn parse_lexer_element(&mut self) -> Result<LexerElement, GrammarError> {
        self.skip_ws_and_comments();
        let atom = match self.peek() {
            Some('~') => {
                self.bump();
                let inner = self.parse_lexer_atom()?;
                match inner {
                    LexerAtom::CharSet(mut cs) => {
                        cs.negated = !cs.negated;
                        LexerAtom::CharSet(cs)
                    }
                    other => LexerAtom::Not(Box::new(other)),
                }
            }
            _ => self.parse_lexer_atom()?,
        };
        let quant = self.parse_quantifier();
        Ok(LexerElement { atom, quant })
    }

    fn parse_lexer_atom(&mut self) -> Result<LexerAtom, GrammarError> {
        self.skip_ws_and_comments();
        match self.peek() {
            Some('\'') => {
                let lit = self.parse_string_literal()?;
                self.skip_ws_and_comments();
                if self.starts_with("..") {
                    self.pos += 2;
                    let end_lit = self.parse_string_literal()?;
                    let start_c = lit.chars().next().unwrap_or('\0');
                    let end_c = end_lit.chars().next().unwrap_or(start_c);
                    Ok(LexerAtom::CharSet(CharSet {
                        negated: false,
                        ranges: vec![CharRange {
                            start: start_c,
                            end: end_c,
                        }],
                    }))
                } else {
                    Ok(LexerAtom::Literal(lit))
                }
            }
            Some('[') => Ok(LexerAtom::CharSet(self.parse_char_set()?)),
            Some('.') => {
                self.bump();
                Ok(LexerAtom::Wildcard)
            }
            Some('(') => {
                self.bump();
                let mut alts = Vec::new();
                loop {
                    let mut elems = Vec::new();
                    loop {
                        self.skip_ws_and_comments();
                        if matches!(self.peek(), None | Some('|') | Some(')')) {
                            break;
                        }
                        if self.peek() == Some('{') {
                            self.skip_braced_block(Some("lexer action/predicate"))?;
                            let _ = self.eat_char('?');
                            continue;
                        }
                        elems.push(self.parse_lexer_element()?);
                    }
                    alts.push(elems);
                    if !self.eat_char('|') {
                        break;
                    }
                }
                self.expect_char(')')?;
                Ok(LexerAtom::Group(alts))
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let id = self.parse_ident()?;
                Ok(LexerAtom::RuleRef(id))
            }
            Some(c) => Err(self.err(format!("unexpected character '{c}' in lexer rule"))),
            None => Err(self.err("unexpected EOF in lexer rule")),
        }
    }

    fn parse_parser_rule(&mut self) -> Result<ParserRule, GrammarError> {
        let start = self.pos;
        let name = self.parse_ident()?;
        self.current_rule = Some(name.clone());

        // Skip optional rule arguments/returns/locals/throws/options/@init/@after
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some('[') {
                self.skip_bracket_block()?;
                continue;
            }
            if self.peek() == Some('@') {
                self.bump();
                let _ = self.parse_ident()?;
                self.skip_braced_block(Some("rule @init/@after"))?;
                continue;
            }
            if let Some(kw) = self.peek_ident() {
                if matches!(kw.as_str(), "returns" | "locals") {
                    let _ = self.parse_ident()?;
                    self.skip_bracket_block()?;
                    continue;
                }
                if kw == "options" {
                    let _ = self.parse_ident()?;
                    self.skip_braced_block(None)?;
                    continue;
                }
            }
            break;
        }

        self.expect_char(':')?;
        let alts = self.parse_parser_alts(false)?;
        self.expect_char(';')?;
        let span = self.lines.span(self.src, start, self.pos);

        let left_recursive = alts.iter().any(|alt| {
            alt.elements.first().is_some_and(|el| {
                matches!(&el.atom, ParserAtom::RuleRef(r) if r == &name)
                    && el.quant == Quantifier::One
            })
        });

        Ok(ParserRule {
            name,
            alts,
            left_recursive,
            span,
        })
    }

    fn parse_parser_alts(&mut self, in_group: bool) -> Result<Vec<ParserAlt>, GrammarError> {
        let mut alts = Vec::new();
        loop {
            let mut assoc = Assoc::Left;
            if let Some(a) = self.parse_element_options()? {
                assoc = a;
            }
            let mut elements = Vec::new();
            let mut label = None;
            loop {
                self.skip_ws_and_comments();
                match self.peek() {
                    None | Some('|') => break,
                    Some(';') if !in_group => break,
                    Some(')') if in_group => break,
                    Some('#') if !in_group => {
                        self.bump();
                        label = Some(self.parse_ident()?);
                        break;
                    }
                    Some('{') => {
                        self.skip_braced_block(Some("parser action/predicate"))?;
                        let _ = self.eat_char('?');
                        continue;
                    }
                    Some('<') => {
                        if let Some(a) = self.parse_element_options()? {
                            assoc = a;
                        }
                        continue;
                    }
                    _ => {
                        elements.push(self.parse_parser_element()?);
                    }
                }
            }
            alts.push(ParserAlt {
                label,
                assoc,
                elements,
            });
            if !self.eat_char('|') {
                break;
            }
        }
        Ok(alts)
    }

    fn parse_parser_element(&mut self) -> Result<ParserElement, GrammarError> {
        self.skip_ws_and_comments();
        // Check optional element label: `foo=bar` or `foo+=bar`
        let mut label = None;
        let mut is_list_label = false;
        let saved = self.pos;
        if let Ok(id) = self.parse_ident() {
            self.skip_ws_and_comments();
            if self.starts_with("+=") {
                self.pos += 2;
                label = Some(id);
                is_list_label = true;
            } else if self.eat_char('=') {
                label = Some(id);
            } else {
                self.pos = saved;
            }
        } else {
            self.pos = saved;
        }

        let atom = match self.peek() {
            Some('~') => {
                self.bump();
                ParserAtom::Not(Box::new(self.parse_parser_atom()?))
            }
            _ => self.parse_parser_atom()?,
        };
        let _ = self.parse_element_options()?;
        let quant = self.parse_quantifier();
        Ok(ParserElement {
            label,
            is_list_label,
            atom,
            quant,
        })
    }

    fn parse_parser_atom(&mut self) -> Result<ParserAtom, GrammarError> {
        self.skip_ws_and_comments();
        match self.peek() {
            Some('\'') => Ok(ParserAtom::Literal(self.parse_string_literal()?)),
            Some('.') => {
                self.bump();
                Ok(ParserAtom::Wildcard)
            }
            Some('(') => {
                self.bump();
                let alts = self.parse_parser_alts(true)?;
                self.expect_char(')')?;
                Ok(ParserAtom::Group(alts))
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let id = self.parse_ident()?;
                // Skip optional rule arguments `expr[1]`
                if self.peek() == Some('[') {
                    self.skip_bracket_block()?;
                }
                if id.chars().next().is_some_and(|ch| ch.is_ascii_uppercase()) {
                    Ok(ParserAtom::TokenRef(id))
                } else {
                    Ok(ParserAtom::RuleRef(id))
                }
            }
            Some(c) => Err(self.err(format!("unexpected character '{c}' in parser rule"))),
            None => Err(self.err("unexpected EOF in parser rule")),
        }
    }
}

fn collect_literals_from_alts(alts: &[ParserAlt], out: &mut Vec<String>) {
    for alt in alts {
        for el in &alt.elements {
            collect_literals_from_atom(&el.atom, out);
        }
    }
}

fn collect_literals_from_atom(atom: &ParserAtom, out: &mut Vec<String>) {
    match atom {
        ParserAtom::Literal(lit) => {
            if !out.contains(lit) {
                out.push(lit.clone());
            }
        }
        ParserAtom::Group(alts) => collect_literals_from_alts(alts, out),
        ParserAtom::Not(inner) => collect_literals_from_atom(inner, out),
        ParserAtom::RuleRef(_) | ParserAtom::TokenRef(_) | ParserAtom::Wildcard => {}
    }
}

pub fn parse_g4(src: &str) -> Result<CompiledGrammar, GrammarError> {
    G4Scanner::new(src).parse_grammar()
}

pub fn merge_split_grammars(
    mut parser: CompiledGrammar,
    lexer: CompiledGrammar,
) -> CompiledGrammar {
    let mut warnings = lexer.portability_warnings;
    warnings.extend(parser.portability_warnings);
    let mut modes = lexer.modes;
    for m in parser.modes {
        if !modes.contains(&m) {
            modes.push(m);
        }
    }
    let mut lexer_rules = lexer.lexer_rules;
    lexer_rules.extend(parser.lexer_rules);
    parser.portability_warnings = Vec::new();
    finalize_grammar(
        parser.name,
        GrammarKind::Combined,
        parser.parser_rules,
        lexer_rules,
        modes,
        warnings,
    )
}

fn finalize_grammar(
    name: String,
    kind: GrammarKind,
    parser_rules: Vec<ParserRule>,
    mut lexer_rules: Vec<LexerRule>,
    modes: Vec<String>,
    portability_warnings: Vec<PortabilityWarning>,
) -> CompiledGrammar {
    let mut literal_to_token: BTreeMap<String, String> = BTreeMap::new();
    for rule in &lexer_rules {
        if !rule.is_fragment {
            if let Some(lit) = &rule.literal_value {
                literal_to_token
                    .entry(lit.clone())
                    .or_insert_with(|| rule.name.clone());
            }
        }
    }

    // Collect implicit string literals from parser rules and prepend them as anonymous tokens
    // so they take priority over generic identifier rules (matching ANTLR4 semantics).
    let mut implicit_literals = Vec::new();
    for pr in &parser_rules {
        collect_literals_from_alts(&pr.alts, &mut implicit_literals);
    }

    let mut synthetic_rules = Vec::new();
    for (idx, lit) in implicit_literals.into_iter().enumerate() {
        if !literal_to_token.contains_key(&lit) {
            let tok_name = format!("T__{idx}");
            literal_to_token.insert(lit.clone(), tok_name.clone());
            synthetic_rules.push(LexerRule {
                name: tok_name,
                is_fragment: false,
                mode: "DEFAULT_MODE".to_string(),
                alts: vec![vec![LexerElement {
                    atom: LexerAtom::Literal(lit.clone()),
                    quant: Quantifier::One,
                }]],
                commands: Vec::new(),
                literal_value: Some(lit),
                span: antlua_core::Span::default(),
            });
        }
    }
    if !synthetic_rules.is_empty() {
        synthetic_rules.extend(lexer_rules);
        lexer_rules = synthetic_rules;
    }

    let entry_rule = parser_rules.first().map(|r| r.name.clone());
    let mut parser_rule_map = BTreeMap::new();
    for (i, r) in parser_rules.iter().enumerate() {
        parser_rule_map.insert(r.name.clone(), i);
    }
    let mut fragment_map = BTreeMap::new();
    for (i, r) in lexer_rules.iter().enumerate() {
        if r.is_fragment {
            fragment_map.insert(r.name.clone(), i);
        }
    }

    CompiledGrammar {
        name,
        kind,
        entry_rule,
        parser_rules,
        parser_rule_map,
        lexer_rules,
        fragment_map,
        literal_to_token,
        modes,
        portability_warnings,
    }
}
