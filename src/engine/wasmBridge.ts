import type {
  BuiltinExample,
  ExecutionBudget,
  GrammarSpec,
  ParseTree,
  QueryResponse,
  RunReport,
} from './types';

interface AntluaWasmExports {
  memory: WebAssembly.Memory;
  antlua_wasm_alloc(len: number): number;
  antlua_wasm_dealloc(ptr: number, len: number): void;
  antlua_wasm_result_ptr(): number;
  antlua_wasm_result_len(): number;
  antlua_wasm_error_ptr(): number;
  antlua_wasm_error_len(): number;
  antlua_describe_grammar(ptr: number, len: number): number;
  antlua_parse(ptr: number, len: number): number;
  antlua_query(ptr: number, len: number): number;
  antlua_run(ptr: number, len: number): number;
  antlua_list_builtins(): number;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8');

export class AntluaWasmBridge {
  private constructor(private readonly exp: AntluaWasmExports) {}

  static async load(url = './antlua.wasm'): Promise<AntluaWasmBridge> {
    const res = await fetch(url);
    if (!res.ok) {
      throw new Error(`Failed to fetch ${url}: ${res.status} ${res.statusText}`);
    }
    let instance: WebAssembly.Instance;
    if (typeof WebAssembly.instantiateStreaming === 'function') {
      try {
        ({ instance } = await WebAssembly.instantiateStreaming(res.clone(), {}));
      } catch {
        const buf = await res.arrayBuffer();
        ({ instance } = await WebAssembly.instantiate(buf, {}));
      }
    } else {
      const buf = await res.arrayBuffer();
      ({ instance } = await WebAssembly.instantiate(buf, {}));
    }
    return new AntluaWasmBridge(instance.exports as unknown as AntluaWasmExports);
  }

  static async fromBytes(bytes: BufferSource): Promise<AntluaWasmBridge> {
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new AntluaWasmBridge(instance.exports as unknown as AntluaWasmExports);
  }

  private callJson<T>(fn: (ptr: number, len: number) => number, payload: unknown): T {
    const bytes = encoder.encode(JSON.stringify(payload));
    const ptr = this.exp.antlua_wasm_alloc(bytes.length);
    let status: number;
    try {
      new Uint8Array(this.exp.memory.buffer, ptr, bytes.length).set(bytes);
      status = fn(ptr, bytes.length);
    } finally {
      this.exp.antlua_wasm_dealloc(ptr, bytes.length);
    }
    return this.readOutput<T>(status);
  }

  private readOutput<T>(status: number): T {
    if (status !== 0) {
      const ePtr = this.exp.antlua_wasm_error_ptr();
      const eLen = this.exp.antlua_wasm_error_len();
      const errBytes = new Uint8Array(this.exp.memory.buffer, ePtr, eLen).slice();
      throw new Error(decoder.decode(errBytes) || 'Unknown WASM error');
    }
    const rPtr = this.exp.antlua_wasm_result_ptr();
    const rLen = this.exp.antlua_wasm_result_len();
    const resBytes = new Uint8Array(this.exp.memory.buffer, rPtr, rLen).slice();
    return JSON.parse(decoder.decode(resBytes)) as T;
  }

  listBuiltins(): BuiltinExample[] {
    const status = this.exp.antlua_list_builtins();
    return this.readOutput<BuiltinExample[]>(status);
  }

  describeGrammar(grammar: string, lexerGrammar?: string): GrammarSpec {
    return this.callJson<GrammarSpec>(this.exp.antlua_describe_grammar, {
      grammar,
      lexer_grammar: lexerGrammar ?? null,
    });
  }

  parse(
    grammar: string,
    input: string,
    startRule?: string,
    lexerGrammar?: string,
  ): ParseTree {
    return this.callJson<ParseTree>(this.exp.antlua_parse, {
      grammar,
      lexer_grammar: lexerGrammar ?? null,
      input,
      start_rule: startRule ?? null,
    });
  }

  query(grammar: string, input: string, query: string, startRule?: string): QueryResponse {
    return this.callJson<QueryResponse>(this.exp.antlua_query, {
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
  }): RunReport {
    const t0 = performance.now();
    const report = this.callJson<RunReport>(this.exp.antlua_run, req);
    report.telemetry.lua_ms = Math.round((performance.now() - t0) * 100) / 100;
    return report;
  }
}
