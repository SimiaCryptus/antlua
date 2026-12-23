use antlua_core::{Channel, PortabilityWarning, Span};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrammarKind {
    Combined,
    Lexer,
    Parser,
}

impl GrammarKind {
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Combined => "combined",
            Self::Lexer => "lexer",
            Self::Parser => "parser",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantifier {
    One,
    Optional,
    ZeroOrMore { greedy: bool },
    OneOrMore { greedy: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assoc {
    Left,
    Right,
}

#[derive(Debug, Clone)]
pub struct CharRange {
    pub start: char,
    pub end: char,
}

#[derive(Debug, Clone)]
pub struct CharSet {
    pub negated: bool,
    pub ranges: Vec<CharRange>,
}

impl CharSet {
    #[must_use]
    pub fn matches(&self, ch: char) -> bool {
        let in_ranges = self.ranges.iter().any(|r| ch >= r.start && ch <= r.end);
        if self.negated {
            !in_ranges
        } else {
            in_ranges
        }
    }
}

#[derive(Debug, Clone)]
pub enum LexerCommand {
    Skip,
    More,
    Channel(Channel),
    Type(String),
    Mode(String),
    PushMode(String),
    PopMode,
}

#[derive(Debug, Clone)]
pub enum LexerAtom {
    Literal(String),
    CharSet(CharSet),
    RuleRef(String),
    Wildcard,
    Group(Vec<Vec<LexerElement>>),
    Not(Box<LexerAtom>),
}

#[derive(Debug, Clone)]
pub struct LexerElement {
    pub atom: LexerAtom,
    pub quant: Quantifier,
}

#[derive(Debug, Clone)]
pub struct LexerRule {
    pub name: String,
    pub is_fragment: bool,
    pub mode: String,
    pub alts: Vec<Vec<LexerElement>>,
    pub commands: Vec<LexerCommand>,
    pub literal_value: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ParserAtom {
    RuleRef(String),
    TokenRef(String),
    Literal(String),
    Wildcard,
    Group(Vec<ParserAlt>),
    Not(Box<ParserAtom>),
}

#[derive(Debug, Clone)]
pub struct ParserElement {
    pub label: Option<String>,
    pub is_list_label: bool,
    pub atom: ParserAtom,
    pub quant: Quantifier,
}

#[derive(Debug, Clone)]
pub struct ParserAlt {
    pub label: Option<String>,
    pub assoc: Assoc,
    pub elements: Vec<ParserElement>,
}

#[derive(Debug, Clone)]
pub struct ParserRule {
    pub name: String,
    pub alts: Vec<ParserAlt>,
    pub left_recursive: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct CompiledGrammar {
    pub name: String,
    pub kind: GrammarKind,
    pub entry_rule: Option<String>,
    pub parser_rules: Vec<ParserRule>,
    pub parser_rule_map: BTreeMap<String, usize>,
    pub lexer_rules: Vec<LexerRule>,
    pub fragment_map: BTreeMap<String, usize>,
    pub literal_to_token: BTreeMap<String, String>,
    pub modes: Vec<String>,
    pub portability_warnings: Vec<PortabilityWarning>,
}
