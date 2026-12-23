import type {
  BackendKind,
  BuiltinExample,
  EngineClient,
  ExecutionBudget,
  GrammarSpec,
  ParseTree,
  QueryResponse,
  RunReport,
} from './types';

export class LocalRustClient implements EngineClient {
  readonly mode: BackendKind;
  readonly label: string;

  constructor(
    private readonly baseUrl: string,
    mode: BackendKind = 'server',
  ) {
    this.mode = mode;
    this.label = mode === 'server' ? 'Local CLI Studio' : 'Paired Local CLI (:7895)';
  }

  static async probe(baseUrl: string, timeoutMs = 900): Promise<boolean> {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), timeoutMs);
    try {
      const res = await fetch(`${baseUrl}/api/v1/health`, { signal: ctrl.signal });
      if (!res.ok) return false;
      const body = (await res.json()) as { ok?: boolean };
      return body.ok === true;
    } catch {
      return false;
    } finally {
      clearTimeout(timer);
    }
  }

  private async postJson<T>(path: string, body: unknown): Promise<T> {
    const res = await fetch(`${this.baseUrl}${path}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    });
    const data = (await res.json()) as T & { error?: string };
    if (!res.ok) {
      throw new Error(data.error ?? `HTTP ${res.status}`);
    }
    return data;
  }

  async listBuiltins(): Promise<BuiltinExample[]> {
    const res = await fetch(`${this.baseUrl}/api/v1/builtins`);
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return (await res.json()) as BuiltinExample[];
  }

  describeGrammar(grammar: string, lexerGrammar?: string): Promise<GrammarSpec> {
    return this.postJson('/api/v1/describe', { grammar, lexer_grammar: lexerGrammar ?? null });
  }

  parse(
    grammar: string,
    input: string,
    startRule?: string,
    lexerGrammar?: string,
  ): Promise<ParseTree> {
    return this.postJson('/api/v1/parse', {
      grammar,
      lexer_grammar: lexerGrammar ?? null,
      input,
      start_rule: startRule ?? null,
    });
  }

  query(grammar: string, input: string, query: string, startRule?: string): Promise<QueryResponse> {
    return this.postJson('/api/v1/query', {
      grammar,
      input,
      query,
      start_rule: startRule ?? null,
    });
  }

  run(req: {
    grammar: string;
    lexer_grammar?: string;
    input: string;
    lua: string;
    start_rule?: string;
    budget?: ExecutionBudget;
    validate_reparse?: boolean;
    file_label?: string;
  }): Promise<RunReport> {
    return this.postJson('/api/v1/run', req);
  }
}
