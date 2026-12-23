import type {
  BuiltinExample,
  EngineClient,
  ExecutionBudget,
  GrammarSpec,
  ParseTree,
  QueryResponse,
  RunReport,
} from './types';

export class WasmWorkerClient implements EngineClient {
  readonly mode = 'wasm' as const;
  readonly label = 'Standalone WASM (Worker)';

  private worker: Worker;
  private nextId = 1;
  private pending = new Map<
    number,
    { resolve: (v: unknown) => void; reject: (e: Error) => void }
  >();
  private readonly wasmUrl: string;

  constructor(wasmUrl = './antlua.wasm') {
    this.wasmUrl = new URL(wasmUrl, window.location.href).href;
    this.worker = this.spawnWorker();
  }

  private spawnWorker(): Worker {
    const w = new Worker(new URL('./wasm.worker.ts', import.meta.url), { type: 'module' });
    w.onmessage = (ev: MessageEvent<{ id: number; ok: boolean; result?: unknown; error?: string }>) => {
      const entry = this.pending.get(ev.data.id);
      if (!entry) return;
      this.pending.delete(ev.data.id);
      if (ev.data.ok) {
        entry.resolve(ev.data.result);
      } else {
        entry.reject(new Error(ev.data.error ?? 'Worker error'));
      }
    };
    w.onerror = (err) => {
      for (const [, p] of this.pending) {
        p.reject(new Error(err.message || 'WASM Worker crashed'));
      }
      this.pending.clear();
    };
    return w;
  }

  private call<T>(
    method: 'listBuiltins' | 'describeGrammar' | 'parse' | 'query' | 'run',
    args: unknown[],
  ): Promise<T> {
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, {
        resolve: resolve as (v: unknown) => void,
        reject,
      });
      this.worker.postMessage({ id, wasmUrl: this.wasmUrl, method, args });
    });
  }

  listBuiltins(): Promise<BuiltinExample[]> {
    return this.call('listBuiltins', []);
  }

  describeGrammar(grammar: string, lexerGrammar?: string): Promise<GrammarSpec> {
    return this.call('describeGrammar', [grammar, lexerGrammar]);
  }

  parse(
    grammar: string,
    input: string,
    startRule?: string,
    lexerGrammar?: string,
  ): Promise<ParseTree> {
    return this.call('parse', [grammar, input, startRule, lexerGrammar]);
  }

  query(grammar: string, input: string, query: string, startRule?: string): Promise<QueryResponse> {
    return this.call('query', [grammar, input, query, startRule]);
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
    return this.call('run', [req]);
  }
}
