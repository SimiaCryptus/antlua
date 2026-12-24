import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  BookOpen,
  CheckCircle2,
  Cpu,
  Download,
  FileCode2,
  GitCompare,
  Info,
  LayoutGrid,
  Play,
  Search,
  Sparkles,
  Terminal,
  TreePine,
  XCircle,
} from 'lucide-react';
import { AboutModal } from './components/AboutModal';
import { CliAgentModal } from './components/CliAgentModal';
import { CodeEditor } from './components/CodeEditor';
import { PanelTabs } from './components/PanelTabs';
import { ParseTreeView } from './components/ParseTreeView';
import { createLogger } from './logger';
import { Workspace } from './workspace/Workspace';
import type { PanelDefinition } from './workspace/types';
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

interface BeforeInstallPromptEvent extends Event {
  prompt(): Promise<void>;
  userChoice: Promise<{ outcome: 'accepted' | 'dismissed' }>;
}

const log = createLogger('app');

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
  const [installPrompt, setInstallPrompt] = useState<BeforeInstallPromptEvent | null>(null);

  const aboutRef = useRef<HTMLDialogElement | null>(null);
  const cliRef = useRef<HTMLDialogElement | null>(null);
  const docsMenuRef = useRef<HTMLDetailsElement | null>(null);

  useEffect(() => {
    const onBeforeInstall = (e: Event) => {
      e.preventDefault();
      setInstallPrompt(e as BeforeInstallPromptEvent);
    };
    const onAppInstalled = () => setInstallPrompt(null);
    const onDocClick = (e: MouseEvent) => {
      const menu = docsMenuRef.current;
      if (menu?.open && e.target instanceof Node && !menu.contains(e.target)) {
        menu.open = false;
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && docsMenuRef.current?.open) {
        docsMenuRef.current.open = false;
      }
    };
    window.addEventListener('beforeinstallprompt', onBeforeInstall);
    window.addEventListener('appinstalled', onAppInstalled);
    document.addEventListener('click', onDocClick);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('beforeinstallprompt', onBeforeInstall);
      window.removeEventListener('appinstalled', onAppInstalled);
      document.removeEventListener('click', onDocClick);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, []);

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
        const msg = err instanceof Error ? err.message : String(err);
        log.error('Execution failed', { error: msg });
        setStatusError(msg);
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
        log.info('Engine initialized', { mode: eng.mode, label: eng.label });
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
          const msg = err instanceof Error ? err.message : String(err);
          log.error('Engine bootstrap failed', { error: msg });
          setStatusError(msg);
        }
      }
    })();
    return () => {
      active = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleSelectExample = useCallback(
    async (id: string) => {
      const ex = builtins.find((b) => b.id === id);
      if (!ex || !client) return;
      setSelectedExampleId(ex.id);
      setGrammar(ex.grammar);
      setStartRule(ex.start_rule);
      setInput(ex.sample_input);
      setLua(ex.sample_lua);
      setQueryText(ex.sample_query);
      await executeAll(client, ex.grammar, ex.sample_input, ex.sample_lua, ex.start_rule, ex.sample_query);
    },
    [builtins, client, executeAll],
  );

  const handleRun = useCallback(() => {
    if (!client) return;
    void executeAll(client, grammar, input, lua, startRule, queryText);
  }, [client, executeAll, grammar, input, lua, queryText, startRule]);

  const handleRunQueryOnly = useCallback(async () => {
    if (!client || !queryText.trim()) return;
    setStatusError(null);
    try {
      const qr = await client.query(grammar, input, queryText, startRule || undefined);
      setQueryRes(qr);
    } catch (err) {
      setStatusError(err instanceof Error ? err.message : String(err));
    }
  }, [client, grammar, input, queryText, startRule]);

  const handleSelectNode = useCallback((node: ParseNode) => {
    setSelectedNodeId(node.id);
    setHighlightLine(node.span.start_line);
  }, []);

  const panels = useMemo<PanelDefinition[]>(
    () => [
      {
        id: 'grammar',
        title: '1. ANTLR4 Grammar (.g4)',
        shortTitle: 'Grammar',
        icon: <FileCode2 className="h-3.5 w-3.5 text-indigo-400" />,
        content: (
          <PanelTabs
            panelId="grammar"
            ariaLabel="Grammar views"
            activeTab={grammarTab}
            onChange={setGrammarTab}
            extraControls={
              <input
                type="text"
                value={startRule}
                onChange={(e) => setStartRule(e.target.value)}
                placeholder="start rule"
                aria-label="Start rule"
                className="w-24 rounded border border-slate-700 bg-slate-800 px-1.5 py-0.5 text-[11px] text-slate-200 focus:border-indigo-500 focus:outline-none"
              />
            }
            tabs={[
              {
                id: 'editor',
                label: '.g4 Source',
                content: <CodeEditor value={grammar} onChange={setGrammar} onRunShortcut={handleRun} />,
              },
              {
                id: 'inspector',
                label: `Inspector (${spec?.rules.length ?? 0})`,
                content: (
                  <div className="h-full overflow-auto p-3 font-mono text-xs">
                    {spec ? (
                      <div className="space-y-3">
                        <div className="text-slate-300">
                          <span className="font-semibold text-indigo-300">{spec.name}</span> ({spec.kind}) — entry:{' '}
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
                                <div className="flex flex-wrap items-center gap-2">
                                  <span className="font-semibold text-sky-300">{r.name}</span>
                                  {r.left_recursive && (
                                    <span className="rounded bg-indigo-900/70 px-1.5 py-0.5 text-[10px] text-indigo-200">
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
                ),
              },
            ]}
          />
        ),
      },
      {
        id: 'input',
        title: '2. Input & Parse Tree (CST)',
        shortTitle: 'Input',
        icon: <TreePine className="h-3.5 w-3.5 text-emerald-400" />,
        content: (
          <PanelTabs
            panelId="input"
            ariaLabel="Input views"
            activeTab={inputTab}
            onChange={setInputTab}
            tabs={[
              {
                id: 'editor',
                label: 'Input',
                content: (
                  <CodeEditor
                    value={input}
                    onChange={setInput}
                    highlightLine={highlightLine}
                    onRunShortcut={handleRun}
                  />
                ),
              },
              {
                id: 'tree',
                label: `Parse Tree (${tree?.nodes.length ?? 0})`,
                content: (
                  <ParseTreeView
                    tree={tree}
                    selectedId={selectedNodeId}
                    onSelect={handleSelectNode}
                    onCopySelector={(sel) => {
                      setQueryText(sel);
                      setLuaTab('query');
                    }}
                  />
                ),
              },
            ]}
          />
        ),
      },
      {
        id: 'lua',
        title: '3. Sandboxed Lua 5.4 & Query',
        shortTitle: 'Lua',
        icon: <Sparkles className="h-3.5 w-3.5 text-amber-400" />,
        content: (
          <PanelTabs
            panelId="lua"
            ariaLabel="Lua and query views"
            activeTab={luaTab}
            onChange={setLuaTab}
            extraControls={
              <label className="flex items-center gap-1 text-[11px] text-slate-400">
                <span>Fuel:</span>
                <select
                  value={maxFuel}
                  onChange={(e) => setMaxFuel(Number(e.target.value))}
                  aria-label="Lua fuel budget"
                  className="rounded border border-slate-700 bg-slate-800 px-1 py-0.5 text-[11px] text-slate-200 focus:border-indigo-500 focus:outline-none"
                >
                  <option value={200_000}>200k</option>
                  <option value={2_000_000}>2M</option>
                  <option value={10_000_000}>10M</option>
                </select>
              </label>
            }
            tabs={[
              {
                id: 'lua',
                label: 'Lua 5.4',
                content: <CodeEditor value={lua} onChange={setLua} language="lua" onRunShortcut={handleRun} />,
              },
              {
                id: 'query',
                label: `Query (${queryRes?.matches.length ?? 0})`,
                content: (
                  <div className="flex h-full min-h-0 flex-col gap-2 p-3">
                    <div className="flex gap-2">
                      <input
                        type="text"
                        value={queryText}
                        onChange={(e) => setQueryText(e.target.value)}
                        placeholder="(ruleName field: (TOKEN) @cap)"
                        aria-label="Structural query pattern"
                        className="min-w-0 flex-1 rounded border border-slate-700 bg-slate-900 px-2.5 py-1.5 font-mono text-xs text-slate-100 focus:border-indigo-500 focus:outline-none"
                      />
                      <button
                        type="button"
                        onClick={() => void handleRunQueryOnly()}
                        className="mobile-tap-target flex shrink-0 items-center gap-1 rounded bg-slate-800 px-3 py-1 text-xs text-slate-100 hover:bg-slate-700"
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
                ),
              },
            ]}
          />
        ),
      },
      {
        id: 'output',
        title: '4. Output & Source Edits',
        shortTitle: 'Output',
        icon: <GitCompare className="h-3.5 w-3.5 text-sky-400" />,
        content: (
          <PanelTabs
            panelId="output"
            ariaLabel="Output views"
            activeTab={outputTab}
            onChange={setOutputTab}
            tabs={[
              {
                id: 'emitted',
                label: `Emitted (${report?.emitted.length ?? 0})`,
                content: (
                  <div className="min-h-0 flex-1 overflow-auto p-3 font-mono text-xs">
                    {report?.error && (
                      <div className="mb-3 rounded border border-rose-700 bg-rose-950/60 p-2 text-rose-200">
                        {report.error}
                      </div>
                    )}
                    <pre className="whitespace-pre-wrap text-slate-200">
                      {report ? JSON.stringify(report.emitted, null, 2) : '[]'}
                    </pre>
                  </div>
                ),
              },
              {
                id: 'diff',
                label: `Diff (${report?.edits.length ?? 0})`,
                content: (
                  <div className="min-h-0 flex-1 overflow-auto p-3 font-mono text-xs">
                    {report?.error && (
                      <div className="mb-3 rounded border border-rose-700 bg-rose-950/60 p-2 text-rose-200">
                        {report.error}
                      </div>
                    )}
                    <div className="space-y-3">
                      {report?.edit_result ? (
                        <>
                          <div className="flex flex-wrap items-center gap-2">
                            {report.edit_result.reparse_ok === true && (
                              <span className="inline-flex items-center gap-1 rounded border border-emerald-700/60 bg-emerald-950 px-2 py-0.5 text-emerald-300">
                                <CheckCircle2 className="h-3.5 w-3.5" /> Re-parse Validated
                              </span>
                            )}
                            {report.edit_result.reparse_ok === false && (
                              <span className="inline-flex items-center gap-1 rounded border border-rose-700/60 bg-rose-950 px-2 py-0.5 text-rose-300">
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
                  </div>
                ),
              },
              {
                id: 'logs',
                label: `Diagnostics (${(report?.parse_diagnostics.length ?? 0) + (report?.logs.length ?? 0)})`,
                content: (
                  <div className="min-h-0 flex-1 overflow-auto p-3 font-mono text-xs">
                    {report?.error && (
                      <div className="mb-3 rounded border border-rose-700 bg-rose-950/60 p-2 text-rose-200">
                        {report.error}
                      </div>
                    )}
                    <div className="space-y-2">
                      {report?.parse_diagnostics.map((d, i) => (
                        <div key={i} className="rounded bg-rose-950/50 p-2 text-rose-200">
                          [{d.span.start_line}:{d.span.start_col}] {d.message}
                        </div>
                      ))}
                      {report?.logs.map((l, i) => (
                        <div key={i} className="flex items-center gap-1.5 text-slate-300">
                          <Terminal className="h-3 w-3 shrink-0 text-slate-500" />
                          <span>{l}</span>
                        </div>
                      ))}
                      {!report?.parse_diagnostics.length && !report?.logs.length && (
                        <div className="text-slate-500">No parse diagnostics or Lua logs.</div>
                      )}
                    </div>
                  </div>
                ),
              },
            ]}
            footer={
              <footer className="flex flex-wrap items-center gap-x-4 gap-y-1 border-t border-slate-800 bg-slate-900/80 px-3 py-1 text-[11px] text-slate-400">
                <span>
                  Fuel:{' '}
                  <strong className="text-slate-200">
                    {report?.telemetry.fuel_used.toLocaleString() ?? 0}
                  </strong>{' '}
                  / {maxFuel.toLocaleString()}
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
            }
          />
        ),
      },
    ],
    [
      grammar,
      grammarTab,
      handleRun,
      handleRunQueryOnly,
      handleSelectNode,
      highlightLine,
      input,
      inputTab,
      lua,
      luaTab,
      maxFuel,
      outputTab,
      queryRes,
      queryText,
      report,
      selectedNodeId,
      spec,
      startRule,
      tree,
    ],
  );

  return (
    <>
      <Workspace
        panels={panels}
        banner={
          statusError ? (
            <div
              role="alert"
              className="flex items-center gap-2 border-b border-rose-800 bg-rose-950/80 px-4 py-1.5 text-xs text-rose-200"
            >
              <XCircle className="h-4 w-4 shrink-0" />
              <span className="truncate">{statusError}</span>
            </div>
          ) : null
        }
        renderTopbar={({ windowsButtonRef, windowsMenuOpen, onToggleWindowsMenu }) => (
          <header className="topbar">
            <div className="topbar-brand">
              <img src="./logo.svg" alt="AntLua logo" className="h-7 w-7 shrink-0 rounded" />
              <div className="min-w-0">
                <div className="truncate text-sm font-semibold tracking-tight text-white">AntLua Studio</div>
                <div className="topbar-subtitle truncate text-[11px] text-slate-400">
                  Input → ANTLR4 (.g4) → Sandboxed Lua 5.4 → Output
                </div>
              </div>
            </div>

            <div className="topbar-controls">
              <div className="flex items-center gap-1.5">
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
                <span>{busy ? 'Running…' : 'Run'}</span>
                <span className="topbar-shortcut-hint text-indigo-200">(Ctrl+Enter)</span>
              </button>

              <label className="flex items-center gap-1.5 text-xs text-slate-300">
                <input
                  type="checkbox"
                  checked={validateReparse}
                  onChange={(e) => setValidateReparse(e.target.checked)}
                  className="accent-indigo-500"
                />
                <span>Re-parse Validate</span>
              </label>
            </div>

            <div className="topbar-right">
              <span
                className={`flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] ${
                  client?.mode === 'wasm'
                    ? 'border-emerald-700/70 bg-emerald-950/60 text-emerald-300'
                    : 'border-sky-700/70 bg-sky-950/60 text-sky-300'
                }`}
              >
                <Cpu className="h-3 w-3 shrink-0" />
                <span>{client ? client.label : 'Loading WASM…'}</span>
              </span>

              <button
                type="button"
                onClick={() => cliRef.current?.showModal()}
                aria-haspopup="dialog"
                title="Native CLI, MCP server & AI agent onboarding"
                className="flex items-center gap-1.5 rounded border border-slate-700 bg-slate-800/80 px-2.5 py-1 text-xs font-medium text-slate-200 hover:bg-slate-800"
              >
                <Terminal className="h-3.5 w-3.5 text-emerald-400" />
                <span>CLI / Agent</span>
              </button>

              <details ref={docsMenuRef} className="docs-menu">
                <summary
                  title="Agent onboarding, CLI, model, format & security docs (HTML & raw Markdown)"
                  className="flex items-center gap-1.5 rounded border border-slate-700 bg-slate-800/80 px-2.5 py-1 text-xs font-medium text-slate-200 hover:bg-slate-800"
                >
                  <BookOpen className="h-3.5 w-3.5 text-sky-400" />
                  <span>Docs</span>
                </summary>
                <nav className="docs-dropdown" aria-label="Documentation">
                  <a href="./onboarding.html" target="_blank" rel="noopener noreferrer">
                    Agent Onboarding
                  </a>
                  <a href="./cli.html" target="_blank" rel="noopener noreferrer">
                    CLI, HTTP &amp; MCP API
                  </a>
                  <a href="./model.html" target="_blank" rel="noopener noreferrer">
                    Model &amp; Algorithm
                  </a>
                  <a href="./format.html" target="_blank" rel="noopener noreferrer">
                    Formats &amp; Lua API
                  </a>
                  <a href="./architecture.html" target="_blank" rel="noopener noreferrer">
                    Architecture
                  </a>
                  <a href="./security.html" target="_blank" rel="noopener noreferrer">
                    Security &amp; Sandboxing
                  </a>
                  <hr />
                  <a href="./onboarding.md" target="_blank" rel="noopener noreferrer" className="docs-raw-link">
                    Raw onboarding.md ↗
                  </a>
                  <a href="./cli.md" target="_blank" rel="noopener noreferrer" className="docs-raw-link">
                    Raw cli.md ↗
                  </a>
                  <a href="./format.md" target="_blank" rel="noopener noreferrer" className="docs-raw-link">
                    Raw format.md ↗
                  </a>
                  <a href="./install.sh" download="install.sh" className="docs-raw-link">
                    Download install.sh ⬇
                  </a>
                </nav>
              </details>

              {installPrompt && (
                <button
                  type="button"
                  onClick={() => {
                    void installPrompt.prompt();
                    void installPrompt.userChoice.finally(() => setInstallPrompt(null));
                  }}
                  title="Install AntLua Studio as an offline app"
                  className="flex items-center gap-1.5 rounded border border-indigo-600/70 bg-indigo-950/70 px-2.5 py-1 text-xs font-medium text-indigo-200 hover:bg-indigo-900/70"
                >
                  <Download className="h-3.5 w-3.5" />
                  <span>Install</span>
                </button>
              )}

              <button
                ref={windowsButtonRef}
                type="button"
                onClick={onToggleWindowsMenu}
                aria-haspopup="menu"
                aria-expanded={windowsMenuOpen}
                className="flex items-center gap-1.5 rounded border border-slate-700 bg-slate-800/80 px-2.5 py-1 text-xs font-medium text-slate-200 hover:bg-slate-800"
              >
                <LayoutGrid className="h-3.5 w-3.5 text-indigo-400" />
                <span>Windows</span>
              </button>

              <a
                href="https://tools.cognotik.com/"
                target="_blank"
                rel="noopener noreferrer"
                aria-label="All Cognotik Tools"
                className="topbar-ext-link rounded border border-slate-700 px-2 py-1 text-xs text-slate-300 hover:bg-slate-800"
              >
                Cognotik Tools ↗
              </a>

              <button
                type="button"
                onClick={() => aboutRef.current?.showModal()}
                className="rounded border border-slate-700 p-1.5 text-slate-300 hover:bg-slate-800"
                aria-label="About AntLua"
                title="About AntLua"
              >
                <Info className="h-4 w-4" />
              </button>
            </div>
          </header>
        )}
      />

      <CliAgentModal dialogRef={cliRef} presetId={selectedExampleId} queryText={queryText} />
      <AboutModal dialogRef={aboutRef} backendLabel={client?.label ?? 'initializing'} />
    </>
  );
}
