# AntLua

> **Formal ANTLR4 grammars + sandboxed Lua 5.4 as a universal structural analysis and validated source-rewriting studio.**

AntLua lets developers and AI coding agents inspect, query, and safely refactor source code or structured text using any target-neutral ANTLR4 (`.g4`) grammar—with **no JVM** and **no per-grammar code generation**. Everything runs at native speed from a single Rust engine compiled to both WebAssembly (offline PWA) and a standalone CLI + MCP server.

---

## What It Does & Why It Matters

Regex search-and-replace breaks on nested syntax, comments, and string literals, while custom compiler plugins take days to build per language. AntLua bridges that gap:

1. **Runtime ANTLR4 Interpreter:** Paste or load any `.g4` grammar (combined or split lexer/parser) and parse input immediately—supporting left-recursive expressions, labeled alternatives (`#MulDiv`), named fields (`callee=ID`), lexer modes, and hidden-channel trivia.
2. **Grammar Reflection:** Inspect rules, left-recursion markers, named fields, token channels, and portability warnings at a glance so you (or an AI agent) never have to guess CST node names.
3. **Fast S-Expression Structural Queries:** Match nested syntax patterns with field constraints, `@captures`, and predicates (`#eq?`, `#match?`, `#has-child?`).
4. **Sandboxed Lua 5.4 Scripting:** Write concise analysis, extraction, and refactoring scripts using `tree:query(...)`, `tree:walk(...)`, `emit(...)`, and the declarative `rewrite { query, where, replace }` combinator—protected by strict instruction fuel and memory budgets.
5. **Validated Byte-Span Source Edits:** Apply exact byte-range replacements that preserve untouched comments and formatting verbatim, preview unified diffs, and automatically re-parse the patched output to verify syntactic validity.

---

## Studio Walkthrough

AntLua Studio is organized into four dockable, resizable workspace panels:

1. **ANTLR4 Grammar (`.g4`):** Edit the grammar source (or pick a built-in starter preset: *JavaScript API Migration*, *Left-Recursive Constant Folding*, *JSON Config Auditor*, *SQL Guardrail*, *GraphQL Field Inventory*) and switch to the **Inspector** tab to browse compiled rules, fields, and portability warnings.
2. **Input & Parse Tree (CST):** Edit sample source text or explore the lossless Concrete Syntax Tree interactively—clicking a node highlights its exact source line and lets you copy a structural selector directly into the Query tab.
3. **Sandboxed Lua 5.4 & Query:** Author fuel-metered Lua 5.4 scripts or test standalone S-expression queries with instant match counts and capture previews.
4. **Output & Source Edits:** Inspect structured JSON records from `emit(...)`, review unified diffs and patched source with a **Re-parse Validated** badge, and check parse diagnostics, Lua logs, and fuel/timing telemetry.

---

## Who It's For

- **Developers & Language Engineers:** Rapidly prototype `.g4` grammars, debug precedence climbing, and test codemods interactively without setting up Java/ANTLR toolchains.
- **AI Coding Agents & Automation Pipelines:** Pair `antlua` via CLI (`antlua describe`, `antlua query`, `antlua run --check`) or stdio MCP (`antlua mcp`) to perform grammar-verified analysis and refactoring with deterministic safety guarantees.
- **Security & Compliance Auditors:** Extract inventories of SQL tables, GraphQL fields, JSON keys, or deprecated API call sites cleanly as structured JSON.

---

## Privacy & Offline Capabilities

- **100% Local-First PWA:** The web studio runs entirely in your browser inside a WebAssembly Web Worker and works offline once installed. No grammars, inputs, or scripts are ever uploaded.
- **Optional Local CLI Pairing:** Launch `antlua serve` locally to unlock parallel multi-file workspace scanning and `.antlua/tools/` recipe storage.

---

## Links

- **Launch AntLua Studio:** [https://antlua.cognotik.com/](https://antlua.cognotik.com/)
- **Agent Onboarding & Docs:** [Onboarding Guide](https://antlua.cognotik.com/onboarding.html) · [CLI & MCP Reference](https://antlua.cognotik.com/cli.html)
- **Source Code:** [github.com/SimiaCryptus/antlua](https://github.com/SimiaCryptus/antlua)
