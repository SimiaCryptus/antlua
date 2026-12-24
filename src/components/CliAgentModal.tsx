import { useState, type RefObject } from 'react';
import { Check, Copy, ExternalLink, FileText, Terminal, X } from 'lucide-react';

const DEFAULT_ORIGIN = 'https://antlua.cognotik.com';

function resolvedBaseUrl(): string {
  if (typeof window !== 'undefined' && /^https?:$/.test(window.location.protocol)) {
    const dir = window.location.pathname.replace(/[^/]*$/, '');
    return `${window.location.origin}${dir}`.replace(/\/+$/, '');
  }
  return DEFAULT_ORIGIN;
}

interface CliAgentModalProps {
  dialogRef: RefObject<HTMLDialogElement | null>;
  presetId: string;
  queryText: string;
}

export function CliAgentModal({ dialogRef, presetId, queryText }: CliAgentModalProps) {
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const baseUrl = resolvedBaseUrl();
  const grammarArg = presetId || 'minijs';
  const sampleQuery = queryText.trim() || '(callExpr callee: (ID) @fn)';

  const installCmd = `curl -fsSL ${baseUrl}/install.sh | sh && antlua --version`;

  const cliCommands = [
    `# 1. Inspect the grammar (rules, fields, left-recursion, compact BNF)`,
    `antlua describe -g ${grammarArg}`,
    ``,
    `# 2. Parse input into a lossless CST (exit 1 on syntax errors with --strict)`,
    `antlua parse -g ${grammarArg} input.txt --format tree --strict`,
    ``,
    `# 3. Run a fast Rust-side S-expression query`,
    `antlua query -g ${grammarArg} -q '${sampleQuery.replace(/'/g, "'\\''")}' input.txt --json`,
    ``,
    `# 4. Run a sandboxed Lua 5.4 script with unified diff & re-parse validation`,
    `antlua run -g ${grammarArg} -s script.lua input.txt --diff`,
    ``,
    `# 5. Launch local studio server or stdio MCP server`,
    `antlua serve --port 7895`,
    `antlua mcp --workspace .`,
  ].join('\n');

  const agentPrompt = [
    `Use the single-binary AntLua CLI (or MCP server) for grammar-verified structural analysis and source rewriting:`,
    ``,
    `1. Install once: curl -fsSL ${baseUrl}/install.sh | sh`,
    `2. Read agent onboarding & full CLI/MCP docs:`,
    `   - Onboarding (raw Markdown): ${baseUrl}/onboarding.md`,
    `   - CLI, HTTP & MCP API (raw Markdown): ${baseUrl}/cli.md`,
    `   - Formats & Lua 5.4 API (raw Markdown): ${baseUrl}/format.md`,
    `3. Print the built-in LLM cheatsheet: antlua prompt`,
    `4. Always reflect the grammar before writing queries or Lua:`,
    `   antlua describe -g <file.g4|minijs|expr|json|sql|graphql> --json`,
    `5. Validate edits with re-parse checking before applying:`,
    `   antlua run -g <grammar> -s rewrite.lua target.src --diff`,
    `   antlua run -g <grammar> -s rewrite.lua target.src --in-place`,
    `6. Or connect via MCP stdio: antlua mcp --workspace .`,
  ].join('\n');

  const mcpSnippet = JSON.stringify(
    {
      mcpServers: {
        antlua: {
          command: 'antlua',
          args: ['mcp', '--workspace', '.'],
        },
      },
    },
    null,
    2,
  );

  const copyText = async (key: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      window.setTimeout(() => {
        setCopiedKey((prev) => (prev === key ? null : prev));
      }, 1800);
    } catch {
      setCopiedKey(null);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby="cli-dialog-title"
      onClick={(e) => {
        if (e.target === dialogRef.current) dialogRef.current?.close();
      }}
      className="m-auto max-h-[88vh] w-full max-w-2xl overflow-auto rounded-lg border border-slate-700 bg-slate-900 p-5 text-slate-100 backdrop:bg-black/75"
    >
      <div className="flex items-center justify-between border-b border-slate-800 pb-3">
        <div className="flex items-center gap-2">
          <Terminal className="h-5 w-5 text-indigo-400" />
          <div>
            <h2 id="cli-dialog-title" className="text-base font-semibold">
              CLI, MCP &amp; AI Agent Onboarding
            </h2>
            <p className="text-[11px] text-slate-400">
              Single-binary Rust CLI, stdio MCP server, and linkable agent documentation
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={() => dialogRef.current?.close()}
          aria-label="Close CLI & Agent dialog"
          className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="mt-4 space-y-4 text-xs">
        {/* Direct Linkable Docs Bar */}
        <div className="flex flex-wrap items-center gap-2 rounded border border-slate-800 bg-slate-950/70 p-2.5">
          <span className="font-semibold text-slate-300">Linkable Docs:</span>
          <a
            href="./onboarding.html"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center gap-1 rounded border border-indigo-700/60 bg-indigo-950/60 px-2 py-1 text-indigo-200 hover:bg-indigo-900/60"
          >
            <FileText className="h-3 w-3" /> onboarding.html
          </a>
          <a
            href="./onboarding.md"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800/80 px-2 py-1 font-mono text-slate-200 hover:bg-slate-700"
          >
            onboarding.md <ExternalLink className="h-3 w-3" />
          </a>
          <a
            href="./cli.html"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center gap-1 rounded border border-indigo-700/60 bg-indigo-950/60 px-2 py-1 text-indigo-200 hover:bg-indigo-900/60"
          >
            <FileText className="h-3 w-3" /> cli.html
          </a>
          <a
            href="./cli.md"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800/80 px-2 py-1 font-mono text-slate-200 hover:bg-slate-700"
          >
            cli.md <ExternalLink className="h-3 w-3" />
          </a>
          <a
            href="./format.md"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800/80 px-2 py-1 font-mono text-slate-200 hover:bg-slate-700"
          >
            format.md <ExternalLink className="h-3 w-3" />
          </a>
        </div>

        {/* Install CLI */}
        <section className="space-y-1.5">
          <div className="flex items-center justify-between">
            <h3 className="font-semibold text-slate-200">1. Install Native CLI</h3>
            <button
              type="button"
              onClick={() => void copyText('install', installCmd)}
              className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2 py-0.5 text-[11px] text-slate-200 hover:bg-slate-700"
            >
              {copiedKey === 'install' ? <Check className="h-3 w-3 text-emerald-400" /> : <Copy className="h-3 w-3" />}
              <span>{copiedKey === 'install' ? 'Copied' : 'Copy'}</span>
            </button>
          </div>
          <pre className="overflow-x-auto rounded border border-slate-800 bg-slate-950 p-2.5 font-mono text-[11px] text-emerald-300">
            {installCmd}
          </pre>
        </section>

        {/* Agent Onboarding Prompt */}
        <section className="space-y-1.5">
          <div className="flex items-center justify-between">
            <h3 className="font-semibold text-slate-200">2. AI Agent Onboarding Prompt</h3>
            <button
              type="button"
              onClick={() => void copyText('agent', agentPrompt)}
              className="inline-flex items-center gap-1 rounded border border-indigo-700 bg-indigo-950 px-2 py-0.5 text-[11px] text-indigo-200 hover:bg-indigo-900"
            >
              {copiedKey === 'agent' ? <Check className="h-3 w-3 text-emerald-400" /> : <Copy className="h-3 w-3" />}
              <span>{copiedKey === 'agent' ? 'Copied Prompt' : 'Copy Agent Prompt'}</span>
            </button>
          </div>
          <pre className="max-h-40 overflow-auto rounded border border-slate-800 bg-slate-950 p-2.5 font-mono text-[11px] text-slate-300">
            {agentPrompt}
          </pre>
        </section>

        {/* Active Preset CLI Commands */}
        <section className="space-y-1.5">
          <div className="flex items-center justify-between">
            <h3 className="font-semibold text-slate-200">
              3. CLI Commands for Current Preset (<code>{grammarArg}</code>)
            </h3>
            <button
              type="button"
              onClick={() => void copyText('cmds', cliCommands)}
              className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2 py-0.5 text-[11px] text-slate-200 hover:bg-slate-700"
            >
              {copiedKey === 'cmds' ? <Check className="h-3 w-3 text-emerald-400" /> : <Copy className="h-3 w-3" />}
              <span>{copiedKey === 'cmds' ? 'Copied' : 'Copy Commands'}</span>
            </button>
          </div>
          <pre className="max-h-44 overflow-auto rounded border border-slate-800 bg-slate-950 p-2.5 font-mono text-[11px] text-sky-200">
            {cliCommands}
          </pre>
        </section>

        {/* MCP Config */}
        <section className="space-y-1.5">
          <div className="flex items-center justify-between">
            <h3 className="font-semibold text-slate-200">4. MCP Client Configuration (stdio)</h3>
            <button
              type="button"
              onClick={() => void copyText('mcp', mcpSnippet)}
              className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2 py-0.5 text-[11px] text-slate-200 hover:bg-slate-700"
            >
              {copiedKey === 'mcp' ? <Check className="h-3 w-3 text-emerald-400" /> : <Copy className="h-3 w-3" />}
              <span>{copiedKey === 'mcp' ? 'Copied' : 'Copy JSON'}</span>
            </button>
          </div>
          <pre className="overflow-x-auto rounded border border-slate-800 bg-slate-950 p-2.5 font-mono text-[11px] text-amber-200">
            {mcpSnippet}
          </pre>
        </section>
      </div>
    </dialog>
  );
}
