use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type NodeId = u32;

/// Exact UTF-8 byte range plus 1-based line and column coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub start_byte: u32,
    pub end_byte: u32,
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

impl Span {
    #[must_use]
    pub fn len(&self) -> usize {
        self.end_byte.saturating_sub(self.start_byte) as usize
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.start_byte >= self.end_byte
    }

    #[must_use]
    pub fn merge(a: Span, b: Span) -> Span {
        if a.start_byte <= b.start_byte {
            let (end_byte, end_line, end_col) = if b.end_byte >= a.end_byte {
                (b.end_byte, b.end_line, b.end_col)
            } else {
                (a.end_byte, a.end_line, a.end_col)
            };
            Span {
                start_byte: a.start_byte,
                start_line: a.start_line,
                start_col: a.start_col,
                end_byte,
                end_line,
                end_col,
            }
        } else {
            Self::merge(b, a)
        }
    }
}

/// Fast O(log L) byte-offset to 1-based (line, col) mapper.
#[derive(Debug, Clone)]
pub struct LineIndex {
    line_starts: Vec<usize>,
}

impl LineIndex {
    #[must_use]
    pub fn new(source: &str) -> Self {
        let mut line_starts = vec![0usize];
        for (idx, b) in source.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self { line_starts }
    }

    #[must_use]
    pub fn line_col(&self, source: &str, byte_offset: usize) -> (u32, u32) {
        let clamped = byte_offset.min(source.len());
        let line_idx = match self.line_starts.binary_search(&clamped) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line_start = self.line_starts[line_idx];
        let col = source
            .get(line_start..clamped)
            .map_or(0, |s| s.chars().count());
        ((line_idx + 1) as u32, (col + 1) as u32)
    }

    #[must_use]
    pub fn span(&self, source: &str, start_byte: usize, end_byte: usize) -> Span {
        let (start_line, start_col) = self.line_col(source, start_byte);
        let (end_line, end_col) = self.line_col(source, end_byte);
        Span {
            start_byte: start_byte as u32,
            end_byte: end_byte as u32,
            start_line,
            start_col,
            end_line,
            end_col,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Default,
    Hidden,
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub kind: String,
    pub text: String,
    pub span: Span,
    pub channel: Channel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodeKind {
    Rule {
        rule_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        alt_label: Option<String>,
    },
    Token {
        token_name: String,
    },
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParseNode {
    pub id: NodeId,
    pub kind: NodeKind,
    pub type_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub span: Span,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leading_trivia: Vec<Token>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trailing_trivia: Vec<Token>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParseDiagnostic {
    pub severity: Severity,
    pub message: String,
    pub span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParseTree {
    pub source: String,
    pub grammar_name: String,
    pub start_rule: String,
    pub root: NodeId,
    pub nodes: Vec<ParseNode>,
    pub diagnostics: Vec<ParseDiagnostic>,
}

impl ParseTree {
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&ParseNode> {
        self.nodes.get(id as usize)
    }

    #[must_use]
    pub fn text(&self, id: NodeId) -> &str {
        let Some(node) = self.node(id) else {
            return "";
        };
        let start = (node.span.start_byte as usize).min(self.source.len());
        let end = (node.span.end_byte as usize).min(self.source.len());
        if start > end {
            return "";
        }
        self.source.get(start..end).unwrap_or("")
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    #[must_use]
    pub fn to_sexpr(&self) -> String {
        let mut out = String::new();
        self.fmt_sexpr(self.root, &mut out);
        out
    }

    fn fmt_sexpr(&self, id: NodeId, out: &mut String) {
        let Some(node) = self.node(id) else {
            return;
        };
        if let Some(field) = &node.field_name {
            out.push_str(field);
            out.push_str(": ");
        }
        if node.children.is_empty() {
            out.push('(');
            out.push_str(&node.type_name);
            let txt = self.text(id);
            if !txt.is_empty() {
                out.push(' ');
                out.push_str(&serde_json::to_string(txt).unwrap_or_default());
            }
            out.push(')');
        } else {
            out.push('(');
            out.push_str(&node.type_name);
            for &child in &node.children {
                out.push(' ');
                self.fmt_sexpr(child, out);
            }
            out.push(')');
        }
    }

    #[must_use]
    pub fn to_indented_tree(&self, max_depth: Option<usize>) -> String {
        let mut out = String::new();
        self.fmt_indented(self.root, 0, max_depth, &mut out);
        out
    }

    fn fmt_indented(&self, id: NodeId, depth: usize, max_depth: Option<usize>, out: &mut String) {
        if let Some(limit) = max_depth {
            if depth > limit {
                return;
            }
        }
        let Some(node) = self.node(id) else {
            return;
        };
        for _ in 0..depth {
            out.push_str("  ");
        }
        if let Some(field) = &node.field_name {
            out.push_str(field);
            out.push_str(": ");
        }
        out.push_str(&node.type_name);
        out.push_str(&format!(
            " [{}:{}-{}:{}]",
            node.span.start_line, node.span.start_col, node.span.end_line, node.span.end_col
        ));
        if node.children.is_empty() {
            let txt = self.text(id);
            if !txt.is_empty() {
                let preview = if txt.len() > 60 {
                    format!("{}...", &txt[..60])
                } else {
                    txt.to_string()
                };
                out.push_str(" = ");
                out.push_str(&serde_json::to_string(&preview).unwrap_or_default());
            }
        }
        out.push('\n');
        for &child in &node.children {
            self.fmt_indented(child, depth + 1, max_depth, out);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AltSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub summary: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleSpec {
    pub name: String,
    pub left_recursive: bool,
    pub alternatives: Vec<AltSpec>,
    pub references: Vec<String>,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenSpec {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub literal: Option<String>,
    pub channel: Channel,
    pub skipped: bool,
    pub mode: String,
    pub is_fragment: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortabilityWarning {
    pub message: String,
    pub span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrammarSpec {
    pub name: String,
    pub kind: String,
    pub entry_rule: Option<String>,
    pub rules: Vec<RuleSpec>,
    pub tokens: Vec<TokenSpec>,
    pub modes: Vec<String>,
    pub portability_warnings: Vec<PortabilityWarning>,
    pub compact_bnf: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryMatch {
    pub root: NodeId,
    pub captures: BTreeMap<String, NodeId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditOp {
    Replace {
        start_byte: u32,
        end_byte: u32,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    InsertBefore {
        byte_offset: u32,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    InsertAfter {
        byte_offset: u32,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Delete {
        start_byte: u32,
        end_byte: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EditPlan {
    pub ops: Vec<EditOp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditResult {
    pub patched: String,
    pub diff: String,
    pub applied_count: usize,
    pub changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reparse_ok: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reparse_diagnostics: Vec<ParseDiagnostic>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ExecutionBudget {
    pub max_fuel: u64,
    pub max_memory_bytes: usize,
    pub max_emits: usize,
    pub max_edits: usize,
}

impl Default for ExecutionBudget {
    fn default() -> Self {
        Self {
            max_fuel: 2_000_000,
            max_memory_bytes: 16 * 1024 * 1024,
            max_emits: 10_000,
            max_edits: 5_000,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunTelemetry {
    pub parse_ms: f64,
    pub lua_ms: f64,
    pub fuel_used: u64,
    pub fuel_limit: u64,
    pub nodes_visited: u64,
    pub matches_found: u64,
    pub edits_applied: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub grammar_name: String,
    pub start_rule: String,
    pub emitted: Vec<serde_json::Value>,
    pub logs: Vec<String>,
    pub edits: Vec<EditOp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit_result: Option<EditResult>,
    pub parse_diagnostics: Vec<ParseDiagnostic>,
    pub portability_warnings: Vec<PortabilityWarning>,
    pub telemetry: RunTelemetry,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltinExample {
    pub id: String,
    pub title: String,
    pub description: String,
    pub grammar_name: String,
    pub grammar: String,
    pub start_rule: String,
    pub sample_input: String,
    pub sample_query: String,
    pub sample_lua: String,
}
