pub mod ast;
pub mod builtins;
pub mod g4_parser;
pub mod lexer;
pub mod parser;

use antlua_core::{AltSpec, Channel, GrammarSpec, ParseTree, RuleSpec, TokenSpec};
use ast::{CompiledGrammar, LexerCommand, ParserAlt, ParserAtom};
pub use builtins::{builtin_examples, get_builtin};
pub use g4_parser::{merge_split_grammars, parse_g4, GrammarError};
pub use parser::parse_input;

/// Compile a single combined `.g4` grammar (or a split grammar when `lexer_g4` is provided).
pub fn compile_grammar(
    grammar_g4: &str,
    lexer_g4: Option<&str>,
) -> Result<CompiledGrammar, GrammarError> {
    let primary = parse_g4(grammar_g4)?;
    if let Some(lex_src) = lexer_g4 {
        let lex_grammar = parse_g4(lex_src)?;
        Ok(merge_split_grammars(primary, lex_grammar))
    } else {
        Ok(primary)
    }
}

/// Produce an agent- and human-readable `GrammarSpec` reflection document.
#[must_use]
pub fn describe_grammar(grammar: &CompiledGrammar) -> GrammarSpec {
    let mut rules = Vec::with_capacity(grammar.parser_rules.len());
    let mut bnf = String::new();

    for rule in &grammar.parser_rules {
        let mut alt_specs = Vec::with_capacity(rule.alts.len());
        let mut refs = Vec::new();
        let mut all_fields = Vec::new();

        bnf.push_str(&rule.name);
        bnf.push_str(" : ");
        for (idx, alt) in rule.alts.iter().enumerate() {
            if idx > 0 {
                bnf.push_str(" | ");
            }
            let summary = summarize_alt(alt, &mut refs, &mut all_fields);
            bnf.push_str(&summary);
            if let Some(lbl) = &alt.label {
                bnf.push_str(" #");
                bnf.push_str(lbl);
            }
            let mut alt_fields = Vec::new();
            for el in &alt.elements {
                if let Some(f) = &el.label {
                    if !alt_fields.contains(f) {
                        alt_fields.push(f.clone());
                    }
                }
            }
            alt_specs.push(AltSpec {
                label: alt.label.clone(),
                summary,
                fields: alt_fields,
            });
        }
        bnf.push_str(" ;\n");

        rules.push(RuleSpec {
            name: rule.name.clone(),
            left_recursive: rule.left_recursive,
            alternatives: alt_specs,
            references: refs,
            fields: all_fields,
        });
    }

    let mut tokens = Vec::with_capacity(grammar.lexer_rules.len());
    for lr in &grammar.lexer_rules {
        let mut channel = Channel::Default;
        let mut skipped = false;
        for cmd in &lr.commands {
            match cmd {
                LexerCommand::Skip => skipped = true,
                LexerCommand::Channel(ch) => channel = ch.clone(),
                _ => {}
            }
        }
        tokens.push(TokenSpec {
            name: lr.name.clone(),
            literal: lr.literal_value.clone(),
            channel,
            skipped,
            mode: lr.mode.clone(),
            is_fragment: lr.is_fragment,
        });
    }

    GrammarSpec {
        name: grammar.name.clone(),
        kind: grammar.kind.as_str().to_string(),
        entry_rule: grammar.entry_rule.clone(),
        rules,
        tokens,
        modes: grammar.modes.clone(),
        portability_warnings: grammar.portability_warnings.clone(),
        compact_bnf: bnf,
    }
}

fn summarize_alt(alt: &ParserAlt, refs: &mut Vec<String>, fields: &mut Vec<String>) -> String {
    let mut parts = Vec::new();
    for el in &alt.elements {
        let mut s = String::new();
        if let Some(lbl) = &el.label {
            s.push_str(lbl);
            s.push_str(if el.is_list_label { "+=" } else { "=" });
            if !fields.contains(lbl) {
                fields.push(lbl.clone());
            }
        }
        s.push_str(&summarize_atom(&el.atom, refs));
        match el.quant {
            ast::Quantifier::One => {}
            ast::Quantifier::Optional => s.push('?'),
            ast::Quantifier::ZeroOrMore { greedy } => s.push_str(if greedy { "*" } else { "*?" }),
            ast::Quantifier::OneOrMore { greedy } => s.push_str(if greedy { "+" } else { "+?" }),
        }
        parts.push(s);
    }
    parts.join(" ")
}

fn summarize_atom(atom: &ParserAtom, refs: &mut Vec<String>) -> String {
    match atom {
        ParserAtom::RuleRef(r) => {
            if !refs.contains(r) {
                refs.push(r.clone());
            }
            r.clone()
        }
        ParserAtom::TokenRef(t) => {
            if !refs.contains(t) {
                refs.push(t.clone());
            }
            t.clone()
        }
        ParserAtom::Literal(lit) => format!("'{lit}'"),
        ParserAtom::Wildcard => ".".to_string(),
        ParserAtom::Not(inner) => format!("~{}", summarize_atom(inner, refs)),
        ParserAtom::Group(alts) => {
            let mut dummy_fields = Vec::new();
            let inner: Vec<String> = alts
                .iter()
                .map(|a| summarize_alt(a, refs, &mut dummy_fields))
                .collect();
            format!("({})", inner.join(" | "))
        }
    }
}

/// Convenience helper: compile `.g4` and parse input in one step.
pub fn parse(
    grammar_g4: &str,
    input: &str,
    start_rule: Option<&str>,
) -> Result<ParseTree, GrammarError> {
    let compiled = compile_grammar(grammar_g4, None)?;
    Ok(parse_input(&compiled, input, start_rule))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_builtin_examples_cleanly() {
        for ex in builtin_examples() {
            let compiled = compile_grammar(&ex.grammar, None)
                .unwrap_or_else(|e| panic!("failed to compile {}: {e}", ex.id));
            let spec = describe_grammar(&compiled);
            assert_eq!(spec.name, ex.grammar_name);
            assert!(!spec.rules.is_empty());
            let tree = parse_input(&compiled, &ex.sample_input, Some(&ex.start_rule));
            assert!(
                tree.is_valid(),
                "builtin {} had diagnostics: {:?}",
                ex.id,
                tree.diagnostics
            );
        }
    }

    #[test]
    fn handles_left_recursion_precedence() {
        let ex = get_builtin("expr").unwrap();
        let tree = parse(&ex.grammar, "x = 1 + 2 * 3;", Some("prog")).unwrap();
        assert!(tree.is_valid(), "{:?}", tree.diagnostics);
        let sexpr = tree.to_sexpr();
        // 1 + (2 * 3): AddSub should wrap MulDiv
        let add_pos = sexpr.find("(AddSub").expect("AddSub present");
        let mul_pos = sexpr.find("(MulDiv").expect("MulDiv present");
        assert!(add_pos < mul_pos, "expected AddSub outside MulDiv: {sexpr}");
    }

    #[test]
    fn emits_portability_warning_for_host_actions() {
        let g4 = r#"
            grammar WithAction;
            @members { int x = 0; }
            start: ID { System.out.println("hi"); } EOF;
            ID: [a-z]+;
            WS: [ \t\r\n]+ -> skip;
        "#;
        let compiled = compile_grammar(g4, None).unwrap();
        let spec = describe_grammar(&compiled);
        assert!(spec.portability_warnings.len() >= 2);
        let tree = parse_input(&compiled, "hello", None);
        assert!(tree.is_valid());
    }
}
