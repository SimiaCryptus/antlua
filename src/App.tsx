import { useCallback, useEffect, useRef, useState } from 'react';
import {
  CheckCircle2,
  Cpu,
  FileCode2,
  GitCompare,
  Info,
  Play,
  Search,
  Sparkles,
  Terminal,
  TreePine,
  XCircle,
} from 'lucide-react';
import { CodeEditor } from './components/CodeEditor';
import { ParseTreeView } from './components/ParseTreeView';
import { createEngineClient } from './engine/client';
import type {
  BuiltinExample,
  EngineClient,
  GrammarSpec,
  ParseNode,
  ParseTree,
  QueryResponse,
  RunReport,
} from './engine/types';

export default function App() {
  const [client, setClient] = useState<EngineClient | null>(null);
  const [builtins, setBuiltins] = useState<BuiltinExample[]>([]);
  const [selectedExampleId, setSelectedExampleId] = useState('minijs');

  const [grammar, setGrammar] = useState('');
  const [startRule, setStartRule] = useState('');
  const [input, setInput] = useState('');
  const [lua, setLua] = useState('');
  const [queryText, setQueryText] = useState('');
  const [validateReparse, setValidateReparse] = useState(true);
  const [maxFuel, setMaxFuel] = useState(2_000_000);

  const [spec, setSpec] = useState<GrammarSpec | null>(null);
  const [tree, setTree] = useState<ParseTree | null>(null);
  const [report, setReport] = useState<RunReport | null>(null);
  const [queryRes, setQueryRes] = useState<QueryResponse | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const [grammarTab, setGrammarTab] = useState<'editor' | 'inspector'>('editor');
  const [inputTab, setInputTab] = useState<'editor' | 'tree'>('editor');
  const [luaTab, setLuaTab] = useState<'lua' | 'query'>('lua');
  const [outputTab, setOutputTab] = useState<'emitted' | 'diff' | 'logs'>('emitted');

  const [selectedNodeId, setSelectedNodeId] = useState<number | null>(null);
  const [highlightLine, setHighlightLine] = useState<number | null>(null);

  const aboutRef = useRef<HTMLDialogElement | null>(null);

  const executeAll = useCallback(
    async (
      eng: EngineClient,
      g: string,
      inp: string,
      luaCode: string,
      sr: string,
      qStr: string,
    ) => {
      setBusy(true);
      setStatusError(null);
      try {
        const [desc, parsed, runRep] = await Promise.all([
          eng.describeGrammar(g),
          eng.parse(g, inp, sr || undefined),
          eng.run({
            grammar: g,
            input: inp,
            lua: luaCode,
            start_rule: sr || undefined,
            validate_reparse: validateReparse,
            budget: {
              max_fuel: maxFuel,
              max_memory_bytes: 16 * 1024 * 1024,
              max_emits: 10_000,
              max_edits: 5_000,
            },
            file_label: `${selectedExampleId}.txt`,
          }),
        ]);
        setSpec(desc);
        setTree(parsed);
        setReport(runRep);
        if (qStr.trim()) {
          try {
            const qr = await eng.query(g, inp, qStr, sr || undefined);
            setQueryRes(qr);
          } catch {
            setQueryRes(null);
          }
        }
      } catch (err) {
        setStatusError(err instanceof Error ? err.message : String(err));
      } finally {
        setBusy(false);
      }
    },
    [maxFuel, selectedExampleId, validateReparse],
  );

  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const eng = await createEngineClient();
        if (!active) return;
        setClient(eng);
        const list = await eng.listBuiltins();
        if (!active) return;
        setBuiltins(list);
        const first = list[0];
        if (first) {
          setSelectedExampleId(first.id);
          setGrammar(first.grammar);
          setStartRule(first.start_rule);
          setInput(first.sample_input);
          setLua(first.sample_lua);
          setQueryText(first.sample_query);
          await executeAll(
            eng,
            first.grammar,
            first.sample_input,
            first.sample_lua,
            first.start_rule,
            first.sample_query,
          );
        }
      } catch (err) {
        if (active) {
          setStatusError(err instanceof Error ? err.message : String(err));
        }
      }
    })();
    return () => {
      active = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleSelectExample = async (id: string) => {
    const ex = builtins.find((b) => b.id === id);
    if (!ex || !client) return;
    setSelectedExampleId(ex.id);
    setGrammar(ex.grammar);
    setStartRule(ex.start_rule);
    setInput(ex.sample_input);
    setLua(ex.sample_lua);
    setQueryText(ex.sample_query);
    await executeAll(client, ex.grammar, ex.sample_input, ex.sample_lua, ex.start_rule, ex.sample_query);
  };

  const handleRun = () => {
    if (!client) return;
    void executeAll(client, grammar, input, lua, startRule, queryText);
  };

  const handleRunQueryOnly = async () => {
    if (!client || !queryText.trim()) return;
    setStatusError(null);
    try {
      const qr = await client.query(grammar, input, queryText, startRule || undefined);
      setQueryRes(qr);
    } catch (err) {
      setStatusError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleSelectNode = (node: ParseNode) => {
    setSelectedNodeId(node.id);
    setHighlightLine(node.span.start_line);
  };

  return (
    <div className="flex h-screen flex-col bg-slate-950 text-slate-100">
      {/* Top Navigation Bar */}
      <header className="flex items-center gap-3 border-b border-slate-800 bg-slate-900/90 px-4 py-2">
        <div className="flex items-center gap-2">
          <img src="./logo.svg" alt="AntLua logo" className="h-7 w-7 rounded" />
          <div>
            <div className="text-sm font-semibold tracking-tight text-white">AntLua Studio</div>
            <div className="text-[11px] text-slate-400">
              Input → ANTLR4 (.g4) → Sandboxed Lua 5.4 → Output
            </div>
          </div>
        </div>

        <div className="ml-4 flex items-center gap-2">
          <label htmlFor="example-select" className="text-xs text-slate-400">
            Preset:
          </label>
          <select
            id="example-select"
            value={selectedExampleId}
            onChange={(e) => void handleSelectExample(e.target.value)}
            className="rounded border border-slate-700 bg-slate-800 px-2.5 py-1 text-xs text-slate-100 focus:border-indigo-500 focus:outline-none"
          >
            {builtins.map((b) => (
              <option key={b.id} value={b.id}>
                {b.title}
              </option>
            ))}
          </select>
        </div>

        <button
          type="button"
          onClick={handleRun}
          disabled={busy || !client}
          className="flex items-center gap-1.5 rounded bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
        >
          <Play className="h-3.5 w-3.5" />
          {busy ? 'Running…' : 'Run (Ctrl+Enter)'}
        </button>

        <label className="flex items-center gap-1.5 text-xs text-slate-300">
          <input
            type="checkbox"
            checked={validateReparse}
            onChange={(e) => setValidateReparse(e.target.checked)}
            className="accent-indigo-500"
          />
          Re-parse Validate
        </label>

        <div className="ml-auto flex items-center gap-2">
          <span
            className={`flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] ${
              client?.mode === 'wasm'
                ? 'border-emerald-700/70 bg-emerald-950/60 text-emerald-300'
                : 'border-sky-700/70 bg-sky-950/60 text-sky-300'
            }`}
          >
            <Cpu className="h-3 w-3" />
            {client ? client.label : 'Loading WASM…'}
          </span>

          <a
            href="https://tools.cognotik.com/"
            target="_blank"
            rel="noreferrer"
            className="rounded border border-slate-700 px-2 py-1 text-xs text-slate-300 hover:bg-slate-800"
          >
            Cognotik Tools ↗
          </a>

          <button
            type="button"
            onClick={() => aboutRef.current?.showModal()}
            className="rounded border border-slate-700 p-1.5 text-slate-300 hover:bg-slate-800"
            aria-label="About AntLua"
          >
            <Info className="h-4 w-4" />
          </button>
        </div>
      </header>

      {statusError && (
        <div className="flex items-center gap-2 border-b border-rose-800 bg-rose-950/80 px-4 py-1.5 text-xs text-rose-200">
          <XCircle className="h-4 w-4 shrink-0" />
          <span className="truncate">{statusError}</span>
        </div>
      )}

      {/* 4-Pane Workbench Grid */}
      <main className="grid min-h-0 flex-1 grid-cols-2 grid-rows-2 gap-px bg-slate-800">
        {/* Pane 1: ANTLR4 Grammar (.g4) */}
        <section className="flex min-h-0 flex-col bg-slate-950">
          <div className="flex items-center justify-between border-b border-slate-800 bg-slate-900/70 px-3 py-1.5">
            <div className="flex items-center gap-2 text-xs font-medium text-slate-200">
              <FileCode2 className="h-3.5 w-3.5 text-indigo-400" />
              <span>1. ANTLR4 Grammar (.g4)</span>
            </div>
            <div className="flex items-center gap-1 text-[11px]">
              <input
                type="text"
                value={startRule}
                onChange={(e) => setStartRule(e.target.value)}
                placeholder="start rule"
                className="w-24 rounded border border-slate-700 bg-slate-800 px-1.5 py-0.5 text-[11px] text-slate-200"
              />
              <TabBtn active={grammarTab === 'editor'} onClick={() => setGrammarTab('editor')}>
                .g4 Source
              </TabBtn>
              <TabBtn active={grammarTab === 'inspector'} onClick={() => setGrammarTab('inspector')}>
                Inspector ({spec?.rules.length ?? 0})
              </TabBtn>
            </div>
          </div>
          <div className="min-h-0 flex-1">
            {grammarTab === 'editor' ? (
              <CodeEditor value={grammar} onChange={setGrammar} onRunShortcut={handleRun} />
            ) : (
              <div className="h-full overflow-auto p-3 font-mono text-xs">
                {spec ? (
                  <div className="space-y-3">
                    <div className="text-slate-300">
                      <span className="text-indigo-300 font-semibold">{spec.name}</span> ({spec.kind}) — entry:{' '}
                      <span className="text-emerald-300">{spec.entry_rule}</span>
                    </div>
                    {spec.portability_warnings.length > 0 && (
                      <div className="rounded border border-amber-700/60 bg-amber-950/40 p-2 text-amber-200">
                        {spec.portability_warnings.map((w, i) => (
                          <div key={i}>⚠ {w.message}</div>
                        ))}
                      </div>
                    )}
                    <div>
                      <div className="mb-1 text-[11px] uppercase tracking-wider text-slate-400">
                        Parser Rules
                      </div>
                      <div className="space-y-1">
                        {spec.rules.map((r) => (
                          <div key={r.name} className="rounded bg-slate-900/90 p-2">
                            <div className="flex items-center gap-2">
                              <span className="text-sky-300 font-semibold">{r.name}</span>
                              {r.left_recursive && (
                                <span className="rounded bg-indigo-900/70 px-1.5 py-0.2 text-[10px] text-indigo-200">
                                  left-recursive
                                </span>
                              )}
                              {r.fields.length > 0 && (
                                <span className="text-[11px] text-amber-300">
                                  fields: {r.fields.join(', ')}
                                </span>
                              )}
                            </div>
                          </div>
                        ))}
                      </div>
                    </div>
                  </div>
                ) : (
                  <div className="text-slate-500">No grammar compiled yet.</div>
                )}
              </div>
            )}
          </div>
        </section>

        {/* Pane 2: Input Source & Parse Tree */}
        <section className="flex min-h-0 flex-col bg-slate-950">
          <div className="flex items-center justify-between border-b border-slate-800 bg-slate-900/70 px-3 py-1.5">
            <div className="flex items-center gap-2 text-xs font-medium text-slate-200">
              <TreePine className="h-3.5 w-3.5 text-emerald-400" />
              <span>2. Input &amp; Parse Tree (CST)</span>
            </div>
            <div className="flex items-center gap-1 text-[11px]">
              <TabBtn active={inputTab === 'editor'} onClick={() => setInputTab('editor')}>
                Input
              </TabBtn>
              <TabBtn active={inputTab === 'tree'} onClick={() => setInputTab('tree')}>
                Parse Tree ({tree?.nodes.length ?? 0})
              </TabBtn>
            </div>
          </div>
          <div className="min-h-0 flex-1">
            {inputTab === 'editor' ? (
              <CodeEditor
                value={input}
                onChange={setInput}
                highlightLine={highlightLine}
                onRunShortcut={handleRun}
              />
            ) : (
              <ParseTreeView
                tree={tree}
                selectedId={selectedNodeId}
                onSelect={handleSelectNode}
                onCopySelector={(sel) => {
                  setQueryText(sel);
                  setLuaTab('query');
                }}
              />
            )}
          </div>
        </section>

        {/* Pane 3: Sandboxed Lua 5.4 Script & Structural Query */}
        <section className="flex min-h-0 flex-col bg-slate-950">
          <div className="flex items-center justify-between border-b border-slate-800 bg-slate-900/70 px-3 py-1.5">
            <div className="flex items-center gap-2 text-xs font-medium text-slate-200">
              <Sparkles className="h-3.5 w-3.5 text-amber-400" />
              <span>3. Sandboxed Lua 5.4 &amp; Query</span>
            </div>
            <div className="flex items-center gap-1 text-[11px]">
              <label className="mr-1 text-slate-400">
                Fuel:
                <select
                  value={maxFuel}
                  onChange={(e) => setMaxFuel(Number(e.target.value))}
                  className="ml-1 rounded border border-slate-700 bg-slate-800 px-1 py-0.5 text-[11px]"
                >
                  <option value={200_000}>200k</option>
                  <option value={2_000_000}>2M</option>
                  <option value={10_000_000}>10M</option>
                </select>
              </label>
              <TabBtn active={luaTab === 'lua'} onClick={() => setLuaTab('lua')}>
                Lua 5.4
              </TabBtn>
              <TabBtn active={luaTab === 'query'} onClick={() => setLuaTab('query')}>
                Query ({queryRes?.matches.length ?? 0})
              </TabBtn>
            </div>
          </div>
          <div className="min-h-0 flex-1">
            {luaTab === 'lua' ? (
              <CodeEditor value={lua} onChange={setLua} language="lua" onRunShortcut={handleRun} />
            ) : (
              <div className="flex h-full flex-col gap-2 p-3">
                <div className="flex gap-2">
                  <input
                    type="text"
                    value={queryText}
                    onChange={(e) => setQueryText(e.target.value)}
                    placeholder="(ruleName field: (TOKEN) @cap)"
                    className="flex-1 rounded border border-slate-700 bg-slate-900 px-2.5 py-1.5 font-mono text-xs text-slate-100 focus:border-indigo-500 focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => void handleRunQueryOnly()}
                    className="flex items-center gap-1 rounded bg-slate-800 px-3 py-1 text-xs text-slate-100 hover:bg-slate-700"
                  >
                    <Search className="h-3.5 w-3.5" /> Match
                  </button>
                </div>
                <div className="min-h-0 flex-1 overflow-auto rounded border border-slate-800 bg-slate-900/60 p-2 font-mono text-xs">
                  {queryRes && tree ? (
                    queryRes.matches.length === 0 ? (
                      <div className="text-slate-500">0 matches.</div>
                    ) : (
                      <div className="space-y-2">
                        {queryRes.matches.map((m, idx) => (
                          <div key={idx} className="rounded bg-slate-950 p-2">
                            <div className="text-sky-300">
                              Match #{idx + 1} (node {m.root})
                            </div>
                            {Object.entries(m.captures).map(([k, nid]) => {
                              const n = tree.nodes[nid];
                              const txt = n ? tree.source.slice(n.span.start_byte, n.span.end_byte) : '';
                              return (
                                <div key={k} className="pl-2 text-slate-300">
                                  <span className="text-amber-300">@{k}</span> ={' '}
                                  <span className="text-emerald-300">{JSON.stringify(txt)}</span>
                                </div>
                              );
                            })}
                          </div>
                        ))}
                      </div>
                    )
                  ) : (
                    <div className="text-slate-500">Enter an S-expression pattern and click Match.</div>
                  )}
                </div>
              </div>
            )}
          </div>
        </section>

        {/* Pane 4: Output, Diff & Telemetry */}
        <section className="flex min-h-0 flex-col bg-slate-950">
          <div className="flex items-center justify-between border-b border-slate-800 bg-slate-900/70 px-3 py-1.5">
            <div className="flex items-center gap-2 text-xs font-medium text-slate-200">
              <GitCompare className="h-3.5 w-3.5 text-sky-400" />
              <span>4. Output &amp; Source Edits</span>
            </div>
            <div className="flex items-center gap-1 text-[11px]">
              <TabBtn active={outputTab === 'emitted'} onClick={() => setOutputTab('emitted')}>
                Emitted ({report?.emitted.length ?? 0})
              </TabBtn>
              <TabBtn active={outputTab === 'diff'} onClick={() => setOutputTab('diff')}>
                Diff ({report?.edits.length ?? 0})
              </TabBtn>
              <TabBtn active={outputTab === 'logs'} onClick={() => setOutputTab('logs')}>
                Diagnostics ({(report?.parse_diagnostics.length ?? 0) + (report?.logs.length ?? 0)})
              </TabBtn>
            </div>
          </div>

          <div className="min-h-0 flex-1 overflow-auto p-3 font-mono text-xs">
            {report?.error && (
              <div className="mb-3 rounded border border-rose-700 bg-rose-950/60 p-2 text-rose-200">
                {report.error}
              </div>
            )}

            {outputTab === 'emitted' && (
              <pre className="whitespace-pre-wrap text-slate-200">
                {report ? JSON.stringify(report.emitted, null, 2) : '[]'}
              </pre>
            )}

            {outputTab === 'diff' && (
              <div className="space-y-3">
                {report?.edit_result ? (
                  <>
                    <div className="flex items-center gap-2">
                      {report.edit_result.reparse_ok === true && (
                        <span className="inline-flex items-center gap-1 rounded bg-emerald-950 px-2 py-0.5 text-emerald-300 border border-emerald-700/60">
                          <CheckCircle2 className="h-3.5 w-3.5" /> Re-parse Validated
                        </span>
                      )}
                      {report.edit_result.reparse_ok === false && (
                        <span className="inline-flex items-center gap-1 rounded bg-rose-950 px-2 py-0.5 text-rose-300 border border-rose-700/60">
                          <XCircle className="h-3.5 w-3.5" /> Re-parse Syntax Errors
                        </span>
                      )}
                      <span className="text-slate-400">
                        {report.edit_result.applied_count} edit(s) applied
                      </span>
                    </div>
                    <pre className="overflow-x-auto rounded border border-slate-800 bg-slate-900 p-2 text-slate-200">
                      {report.edit_result.diff || '(no diff)'}
                    </pre>
                    <div>
                      <div className="mb-1 text-[11px] uppercase text-slate-400">Patched Source</div>
                      <pre className="overflow-x-auto rounded border border-slate-800 bg-slate-900 p-2 text-emerald-200">
                        {report.edit_result.patched}
                      </pre>
                    </div>
                  </>
                ) : (
                  <div className="text-slate-500">
                    No source edits emitted. Use <code>edits:replace(node, text)</code> or{' '}
                    <code>rewrite &#123; ... &#125;</code> in Lua.
                  </div>
                )}
              </div>
            )}

            {outputTab === 'logs' && (
              <div className="space-y-2">
                {report?.parse_diagnostics.map((d, i) => (
                  <div key={i} className="rounded bg-rose-950/50 p-2 text-rose-200">
                    [{d.span.start_line}:{d.span.start_col}] {d.message}
                  </div>
                ))}
                {report?.logs.map((l, i) => (
                  <div key={i} className="flex items-center gap-1.5 text-slate-300">
                    <Terminal className="h-3 w-3 text-slate-500" />
                    <span>{l}</span>
                  </div>
                ))}
                {!report?.parse_diagnostics.length && !report?.logs.length && (
                  <div className="text-slate-500">No parse diagnostics or Lua logs.</div>
                )}
              </div>
            )}
          </div>

          {/* Telemetry Footer */}
          <footer className="flex items-center gap-4 border-t border-slate-800 bg-slate-900/80 px-3 py-1 text-[11px] text-slate-400">
            <span>
              Fuel: <strong className="text-slate-200">{report?.telemetry.fuel_used.toLocaleString() ?? 0}</strong> /{' '}
              {maxFuel.toLocaleString()}
            </span>
            <span>
              Matches: <strong className="text-slate-200">{report?.telemetry.matches_found ?? 0}</strong>
            </span>
            <span>
              Edits: <strong className="text-slate-200">{report?.telemetry.edits_applied ?? 0}</strong>
            </span>
            <span className="ml-auto">
              Time: <strong className="text-slate-200">{report?.telemetry.lua_ms ?? 0} ms</strong>
            </span>
          </footer>
        </section>
      </main>

      {/* Standard About Modal */}
      <dialog
        ref={aboutRef}
        className="m-auto max-w-lg rounded-lg border border-slate-700 bg-slate-900 p-5 text-slate-100 backdrop:bg-black/70"
      >
        <div className="flex items-center justify-between border-b border-slate-800 pb-3">
          <div className="flex items-center gap-2">
            <img src="./logo.svg" alt="AntLua" className="h-6 w-6" />
            <h2 className="text-base font-semibold">About AntLua</h2>
          </div>
          <button
            type="button"
            onClick={() => aboutRef.current?.close()}
            className="rounded px-2 py-0.5 text-xs text-slate-400 hover:bg-slate-800"
          >
            Close
          </button>
        </div>
        <div className="mt-3 space-y-2 text-xs text-slate-300 leading-relaxed">
          <p>
            <strong>AntLua</strong> turns formal ANTLR4 (<code>.g4</code>) grammars into a universal
            structural analysis and rewriting substrate powered by a fuel-metered{' '}
            <strong>Lua 5.4</strong> VM (<code>piccolo</code>) compiled to both native Rust and
            zero-glue WebAssembly.
          </p>
          <p>
            Run <code>antlua serve</code> locally to unlock workspace scanning and MCP stdio agent
            integration (<code>antlua mcp</code>).
          </p>
          <p className="text-slate-400">
            Backend: <code>{client?.label ?? 'initializing'}</code> • License: MIT OR Apache-2.0
          </p>
        </div>
      </dialog>
    </div>
  );
}

function TabBtn({
  active,
  onClick,
  children,
}: {
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`rounded px-2 py-0.5 ${
        active ? 'bg-indigo-600 text-white' : 'text-slate-400 hover:bg-slate-800 hover:text-slate-200'
      }`}
    >
      {children}
    </button>
  );
}
