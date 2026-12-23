import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { AntluaWasmBridge } from './wasmBridge';

const wasmPath = resolve(process.cwd(), 'public', 'antlua.wasm');

describe('AntluaWasmBridge (raw C-ABI WASM parity)', () => {
  it('has zero unexpected WASM host imports', () => {
    const bytes = readFileSync(wasmPath);
    const mod = new WebAssembly.Module(bytes);
    expect(WebAssembly.Module.imports(mod)).toEqual([]);
  });

  it('runs all built-in ANTLR4 + Lua 5.4 recipes with valid re-parse', async () => {
    const bridge = await AntluaWasmBridge.fromBytes(readFileSync(wasmPath));
    const builtins = bridge.listBuiltins();
    expect(builtins.length).toBeGreaterThanOrEqual(5);

    for (const ex of builtins) {
      const spec = bridge.describeGrammar(ex.grammar);
      expect(spec.name).toBe(ex.grammar_name);
      expect(spec.rules.length).toBeGreaterThan(0);

      const tree = bridge.parse(ex.grammar, ex.sample_input, ex.start_rule);
      expect(tree.diagnostics).toEqual([]);

      const q = bridge.query(ex.grammar, ex.sample_input, ex.sample_query, ex.start_rule);
      expect(q.matches.length).toBeGreaterThan(0);

      const report = bridge.run({
        grammar: ex.grammar,
        input: ex.sample_input,
        lua: ex.sample_lua,
        start_rule: ex.start_rule,
        validate_reparse: true,
        file_label: `${ex.id}.txt`,
      });
      expect(report.error).toBeUndefined();
      expect(report.emitted.length).toBeGreaterThan(0);
      if (report.edit_result) {
        expect(report.edit_result.reparse_ok).toBe(true);
        expect(report.edit_result.changed).toBe(true);
      }
    }
  });

  it('enforces Lua instruction fuel limits inside WASM', async () => {
    const bridge = await AntluaWasmBridge.fromBytes(readFileSync(wasmPath));
    const jsonEx = bridge.listBuiltins().find((b) => b.id === 'json')!;
    const report = bridge.run({
      grammar: jsonEx.grammar,
      input: jsonEx.sample_input,
      lua: 'while true do end',
      start_rule: jsonEx.start_rule,
      budget: {
        max_fuel: 25_000,
        max_memory_bytes: 8 * 1024 * 1024,
        max_emits: 1000,
        max_edits: 1000,
      },
    });
    expect(report.error).toContain('fuel budget');
  });
});
