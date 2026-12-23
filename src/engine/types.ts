export interface Span {
  start_byte: number;
  end_byte: number;
  start_line: number;
  start_col: number;
  end_line: number;
  end_col: number;
}

export interface Token {
  kind: string;
  text: string;
  span: Span;
  channel: 'default' | 'hidden' | { custom: string };
}

export interface ParseNode {
  id: number;
  kind:
    | { kind: 'rule'; rule_name: string; alt_label?: string }
    | { kind: 'token'; token_name: string }
    | { kind: 'error' };
  type_name: string;
  field_name?: string;
  parent?: number;
  children: number[];
  span: Span;
  leading_trivia?: Token[];
  trailing_trivia?: Token[];
}

export interface ParseDiagnostic {
  severity: 'error' | 'warning' | 'info';
  message: string;
  span: Span;
  rule?: string;
}

export interface ParseTree {
  source: string;
  grammar_name: string;
  start_rule: string;
  root: number;
  nodes: ParseNode[];
  diagnostics: ParseDiagnostic[];
}

export interface AltSpec {
  label?: string;
  summary: string;
  fields: string[];
}

export interface RuleSpec {
  name: string;
  left_recursive: boolean;
  alternatives: AltSpec[];
  references: string[];
  fields: string[];
}

export interface TokenSpec {
  name: string;
  literal?: string;
  channel: 'default' | 'hidden' | { custom: string };
  skipped: boolean;
  mode: string;
  is_fragment: boolean;
}

export interface PortabilityWarning {
  message: string;
  span: Span;
  rule?: string;
}

export interface GrammarSpec {
  name: string;
  kind: string;
  entry_rule?: string;
  rules: RuleSpec[];
  tokens: TokenSpec[];
  modes: string[];
  portability_warnings: PortabilityWarning[];
  compact_bnf: string;
}

export interface QueryMatch {
  root: number;
  captures: Record<string, number>;
}

export interface QueryResponse {
  matches: QueryMatch[];
  diagnostics: ParseDiagnostic[];
}

export interface EditOp {
  op: 'replace' | 'insert_before' | 'insert_after' | 'delete';
  start_byte?: number;
  end_byte?: number;
  byte_offset?: number;
  text?: string;
  label?: string;
}

export interface EditResult {
  patched: string;
  diff: string;
  applied_count: number;
  changed: boolean;
  reparse_ok?: boolean;
  reparse_diagnostics?: ParseDiagnostic[];
}

export interface ExecutionBudget {
  max_fuel: number;
  max_memory_bytes: number;
  max_emits: number;
  max_edits: number;
}

export interface RunTelemetry {
  parse_ms: number;
  lua_ms: number;
  fuel_used: number;
  fuel_limit: number;
  nodes_visited: number;
  matches_found: number;
  edits_applied: number;
}

export interface RunReport {
  grammar_name: string;
  start_rule: string;
  emitted: unknown[];
  logs: string[];
  edits: EditOp[];
  edit_result?: EditResult;
  parse_diagnostics: ParseDiagnostic[];
  portability_warnings: PortabilityWarning[];
  telemetry: RunTelemetry;
  error?: string;
}

export interface BuiltinExample {
  id: string;
  title: string;
  description: string;
  grammar_name: string;
  grammar: string;
  start_rule: string;
  sample_input: string;
  sample_query: string;
  sample_lua: string;
}

export type BackendKind = 'server' | 'paired-local' | 'wasm';

export interface EngineClient {
  readonly mode: BackendKind;
  readonly label: string;
  listBuiltins(): Promise<BuiltinExample[]>;
  describeGrammar(grammar: string, lexerGrammar?: string): Promise<GrammarSpec>;
  parse(grammar: string, input: string, startRule?: string, lexerGrammar?: string): Promise<ParseTree>;
  query(grammar: string, input: string, query: string, startRule?: string): Promise<QueryResponse>;
  run(req: {
    grammar: string;
    lexer_grammar?: string;
    input: string;
    lua: string;
    start_rule?: string;
    budget?: ExecutionBudget;
    validate_reparse?: boolean;
    file_label?: string;
  }): Promise<RunReport>;
}
