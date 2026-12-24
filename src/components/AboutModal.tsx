import { useEffect, useState, type RefObject } from 'react';
import { Check, Copy, ExternalLink, ShieldCheck, X } from 'lucide-react';
import {
  buildDiagnosticsReport,
  getLogLevel,
  onLogLevelChange,
  setLogLevel,
  type LogLevel,
} from '../logger';

interface AboutModalProps {
  dialogRef: RefObject<HTMLDialogElement | null>;
  backendLabel: string;
}

const LOG_LEVELS: readonly LogLevel[] = ['silent', 'error', 'warn', 'info', 'debug'];

export function AboutModal({ dialogRef, backendLabel }: AboutModalProps) {
  const [level, setLevel] = useState<LogLevel>(() => getLogLevel());
  const [copied, setCopied] = useState(false);

  useEffect(() => onLogLevelChange(setLevel), []);

  const handleCopyDiagnostics = async () => {
    try {
      const bundle = buildDiagnosticsReport({ backend: backendLabel });
      await navigator.clipboard.writeText(bundle);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby="about-dialog-title"
      onClick={(e) => {
        if (e.target === dialogRef.current) dialogRef.current?.close();
      }}
      className="m-auto max-h-[88vh] w-full max-w-lg overflow-auto rounded-lg border border-slate-700 bg-slate-900 p-5 text-slate-100 backdrop:bg-black/75"
    >
      <div className="flex items-center justify-between border-b border-slate-800 pb-3">
        <div className="flex items-center gap-2.5">
          <img src="./logo.svg" alt="AntLua emblem" className="h-7 w-7 rounded" />
          <div>
            <h2 id="about-dialog-title" className="text-base font-semibold">
              About AntLua Studio
            </h2>
            <p className="text-[11px] text-slate-400">v0.1.0 · MIT OR Apache-2.0</p>
          </div>
        </div>
        <button
          type="button"
          onClick={() => dialogRef.current?.close()}
          aria-label="Close About dialog"
          className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="mt-3.5 space-y-3.5 text-xs leading-relaxed text-slate-300">
        <p>
          <strong>AntLua</strong> turns formal ANTLR4 (<code>.g4</code>) grammars into a universal
          structural analysis and validated source-rewriting engine powered by a fuel-metered{' '}
          <strong>Lua 5.4</strong> VM (<code>piccolo</code>) compiled to both native Rust and
          zero-glue WebAssembly.
        </p>

        <div className="flex items-start gap-2 rounded border border-emerald-800/60 bg-emerald-950/40 p-2.5 text-emerald-200">
          <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0 text-emerald-400" />
          <span>
            <strong>Local-First Privacy:</strong> Runs 100% locally in your browser via WebAssembly
            (or your local <code>antlua serve</code> process). No grammars, inputs, or scripts are
            ever uploaded.
          </span>
        </div>

        {/* Standard Links */}
        <div className="grid grid-cols-2 gap-1.5">
          <a
            href="https://tools.cognotik.com/"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center justify-between rounded border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-slate-200 hover:border-indigo-500/60 hover:text-indigo-200"
          >
            <span>Cognotik Tools Portal</span>
            <ExternalLink className="h-3 w-3 text-slate-400" />
          </a>
          <a
            href="https://tools.cognotik.com/companion/antlua/"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center justify-between rounded border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-slate-200 hover:border-indigo-500/60 hover:text-indigo-200"
          >
            <span>Portal Companion Page</span>
            <ExternalLink className="h-3 w-3 text-slate-400" />
          </a>
          <a
            href="https://github.com/SimiaCryptus/antlua"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center justify-between rounded border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-slate-200 hover:border-indigo-500/60 hover:text-indigo-200"
          >
            <span>Source Code (GitHub)</span>
            <ExternalLink className="h-3 w-3 text-slate-400" />
          </a>
          <a
            href="https://github.com/SimiaCryptus/antlua/issues"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center justify-between rounded border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-slate-200 hover:border-indigo-500/60 hover:text-indigo-200"
          >
            <span>Report an Issue</span>
            <ExternalLink className="h-3 w-3 text-slate-400" />
          </a>
          <a
            href="./onboarding.html"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center justify-between rounded border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-slate-200 hover:border-indigo-500/60 hover:text-indigo-200"
          >
            <span>Agent Onboarding Docs</span>
            <ExternalLink className="h-3 w-3 text-slate-400" />
          </a>
          <a
            href="./cli.html"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center justify-between rounded border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-slate-200 hover:border-indigo-500/60 hover:text-indigo-200"
          >
            <span>CLI &amp; MCP Reference</span>
            <ExternalLink className="h-3 w-3 text-slate-400" />
          </a>
        </div>

        {/* Runtime & Diagnostics */}
        <div className="space-y-2 rounded border border-slate-800 bg-slate-950/60 p-3">
          <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
            Runtime &amp; Diagnostics
          </div>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-slate-400">
              Backend: <code className="text-slate-200">{backendLabel}</code>
            </span>
            <span className="text-slate-400">
              Runtime: <code className="text-slate-200">Rust + piccolo 0.3 + Monaco</code>
            </span>
          </div>
          <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
            <label className="flex items-center gap-2 text-slate-300">
              <span>Log Level:</span>
              <select
                value={level}
                onChange={(e) => setLogLevel(e.target.value as LogLevel)}
                aria-label="Application log level"
                className="rounded border border-slate-700 bg-slate-800 px-2 py-1 text-xs text-slate-100 focus:border-indigo-500 focus:outline-none"
              >
                {LOG_LEVELS.map((lvl) => (
                  <option key={lvl} value={lvl}>
                    {lvl}
                  </option>
                ))}
              </select>
            </label>
            <button
              type="button"
              onClick={() => void handleCopyDiagnostics()}
              className="inline-flex items-center gap-1.5 rounded border border-slate-700 bg-slate-800 px-2.5 py-1 text-xs text-slate-200 hover:bg-slate-700"
            >
              {copied ? <Check className="h-3.5 w-3.5 text-emerald-400" /> : <Copy className="h-3.5 w-3.5" />}
              <span>{copied ? 'Diagnostics Copied' : 'Copy Diagnostics'}</span>
            </button>
          </div>
        </div>
      </div>
    </dialog>
  );
}
