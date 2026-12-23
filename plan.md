# AntLua (`antlua`) — Architecture & Implementation Plan

> **Pipeline:** `Input ──▶ ANTLR4 (.g4) ──▶ Parse Tree (CST) ──▶ Sandboxed Lua 5.4 ──▶ Structured Output / Validated Source Edits`
>
> **Distribution:** Single-binary native Rust CLI + local studio (`antlua`) & offline-first Rust/WASM PWA (`https://antlua.cognotik.com`), following [Tools/docs/rust-wasm-pwa-cli-best-practices.md](../../docs/rust-wasm-pwa-cli-best-practices.md) (Flavor B: Hybrid Studio).

---

## Table of Contents

1. [Vision & Product Framing](#1-vision--product-framing)
2. [Technical Research & Key Architectural Decisions](#2-technical-research--key-architectural-decisions)
3. [System Architecture & Dual-Mode Data Flow](#3-system-architecture--dual-mode-data-flow)
4. [Cargo Workspace & Crate Topology](#4-cargo-workspace--crate-topology)
5. [Core Engine Specifications](#5-core-engine-specifications)
6. [Sandboxed Lua 5.4 API & Rewriting Combinators](#6-sandboxed-lua-54-api--rewriting-combinators)
7. [Raw C-ABI WASM & Web Worker Bridge](#7-raw-c-abi-wasm--web-worker-bridge)
8. [CLI, Local Axum Server, MCP Server & Tool Cache](#8-cli-local-axum-server-mcp-server--tool-cache)
9. [Interactive Studio UI & Dual-Mode PWA](#9-interactive-studio-ui--dual-mode-pwa)
10. [Quality Gates, Parity Testing, CI/CD & Deployment](#10-quality-gates-parity-testing-cicd--deployment)
11. [Phased Implementation Roadmap](#11-phased-implementation-roadmap)

---

## 1. Vision & Product Framing

**AntLua** (`antlua`) turns formal **ANTLR4 grammars (`.g4`)** into a **universal, executable structural interface** for coding agents and developers.

Traditional static analysis tools hardcode fixed capabilities per language (`Language → Parser → Handwritten Visitors → Fixed Tool`). AntLua inverts that model:

```text
Language / Format (.g4 Grammar) ──▶ Parse Tree (CST) ──▶ Lua 5.4 Script (Agent or Human) ──▶ Structured Output / Source Diff
```

### Core Design Principles

1. **Universal Protocol, Not a Universal AST:** AntLua never tries to normalize Java, SQL, JSON, C, and custom DSLs into one bloated universal AST schema. Each grammar produces its own language-specific parse tree; AntLua exposes a **single universal protocol** (`grammar.describe()`, `tree:query()`, `tree:walk()`, `edits:replace()`, `emit()`) across every grammar.
2. **Focus Strictly on `Input → ANTLR (→ WASM) → Lua → Output`:** Other DSLs (Tree-sitter, ast-grep, Stratego, Comby) inform the design (e.g., S-expression structural queries and source-range edits), but AntLua's runtime is strictly **ANTLR4 `.g4` grammars** feeding a **sandboxed Lua 5.4 VM** compiled to both native Rust and `wasm32-unknown-unknown`.
3. **Host-Side Scanning, Lua-Side Logic:** Expensive tree traversal and structural pattern matching execute inside Rust (`antlua-query`). Lua is invoked only on matched nodes or explicit walks, keeping repository-scale analysis fast even across the host/VM boundary.
4. **Source-Range Edits Over AST Pretty-Printing:** Transformations produce validated byte-range edits (`replace`, `insert`, `delete`) anchored to exact ANTLR token spans—preserving untouched comments, whitespace, and formatting without needing per-language pretty-printers—and optionally **re-parse the patched output** against the same `.g4` grammar to verify syntactic validity.
5. **Deterministic Sandboxing & Epistemic Honesty:** Every Lua script executes inside a strict instruction-fuel and memory budget with zero OS/FS/network privileges. Outputs explicitly distinguish **Level 1 (Syntactic/Structural)** results from higher-level semantic inferences.
6. **Reusable Agent-Synthesized Tools:** Successful Lua analysis and rewrite scripts can be saved as versioned `.antlua.lua` tool artifacts (with grammar binding, description, and self-test fixtures) so repositories accumulate reusable structural tools over time.

---

## 2. Technical Research & Key Architectural Decisions

Before locking the architecture, two non-trivial Rust + `wasm32-unknown-unknown` engineering constraints were researched and resolved.

### 2.1 Lua 5.4 VM on `wasm32-unknown-unknown`: `piccolo` vs. `mlua` vs. `rilua`

| Candidate | Lua Version | Pure Rust? | `wasm32-unknown-unknown` Support | Sandboxing & Fuel Metering | Decision |
| --- | --- | --- | --- | --- | --- |
| **`piccolo`** (`kyren/piccolo`) | **Lua 5.4** | Yes (safe Rust + `gc-arena`) | **First-class** — compiles directly with zero C toolchain | **Built-in stackless `Executor::step(&mut fuel)` + `gc-arena` memory tracking + cooperative `Fuel` in Rust callbacks** | **Primary Runtime** (Native + WASM) |
| **`mlua`** (`lua54` + `vendored`) | Lua 5.4 (C PUC-Rio) | No (C `setjmp`/`longjmp`) | **Blocked on bare `wasm32-unknown-unknown`** — requires `wasi-sdk` + `-fwasm-exceptions` + WASI sysroot linking | Hook-based (`set_hook` instruction count); C allocator limits | Optional native-only feature (`mlua-native`) if full C-Lua parity is ever needed |
| **`rilua`** | Lua 5.1.1 only | Yes (0 deps) | Native `wasm32-unknown-unknown` | No stackless fuel stepper; lacks Lua 5.3/5.4 integers, `//`, bitwise ops, `utf8` | Rejected (5.1-only) |

**Decision:** Standardize on **`piccolo`** behind an internal `LuaEngine` trait in `crates/antlua-lua`:

- **Single-opcode DoS mitigation:** Because Lua's `string.find`/`string.match`/`string.gsub` execute inside a single VM opcode, AntLua caps pattern length/backtracking budget on Lua string pattern functions and exposes a linear-time `re.match` / `re.find_all` helper backed by Rust's `regex` crate (which guarantees $O(n)$ matching and deducts fuel proportionally to input length).
- **Deterministic execution:** Every Rust callback (`tree:query`, `tree:walk`, `edits:replace`, `emit`) accepts `piccolo::Fuel` and deducts fuel per visited node/emitted byte so runaway scripts terminate cleanly with a structured `BudgetExceeded` error.

### 2.2 Dynamic ANTLR4 `.g4` Parsing in Rust & WASM (Zero JVM)

**Research Finding:** Official ANTLR4 provides a runtime `ParserInterpreter` / `LexerInterpreter` in Java/C++/Python, but Rust ANTLR crates (`antlr4rust`, `antlr-rust-runtime`) are **ahead-of-time (AOT) code generators** that require running a generator and `rustc` per grammar. Neither supports loading an arbitrary user-supplied `.g4` grammar at runtime inside a static browser WASM binary.

**Decision:** Build **`crates/antlua-antlr`** as a clean-room, pure-Rust, zero-JVM **ANTLR4 `.g4` Compiler & Interpreter** that compiles any target-neutral `.g4` grammar into an in-memory Lexer + Parser machine at runtime in both native Rust and WASM:

1. **Supported `.g4` Grammar Subset (Target-Neutral ANTLR4):**
   - Combined grammars (`grammar Foo;`) and split grammars (`lexer grammar FooLexer;` + `parser grammar FooParser;` linked via `options { tokenVocab = FooLexer; }`).
   - Lexer rules, `fragment` rules, string literals (`'if'`), character ranges (`'a'..'z'`), character sets (`[a-zA-Z0-9_]`), negated sets (`~["\r\n]`), wildcard `.`, EBNF quantifiers (`*`, `+`, `?`, non-greedy `*?`, `+?`, `??`).
   - Lexer commands: `-> skip`, `-> channel(HIDDEN)` (and custom channels), `-> type(T)`, `-> more`, `-> mode(M)`, `-> pushMode(M)`, `-> popMode`.
   - Parser rules, labeled alternatives (`# AddExpr`), labeled elements (`left=expr`, `args+=arg`), subrules `(a | b)*`, implicit literal tokens, and `EOF`.
   - **Direct left-recursion transformation:** Automatically rewrites ANTLR4-style left-recursive expression rules (`expr: expr ('*'|'/') expr | expr ('+'|'-') expr | INT;`) into precedence-climbing / Pratt-aware parsing rules (preserving ANTLR4's top-to-bottom precedence and `<assoc=right>` annotations).
2. **Explicit Portability Diagnostics for Target-Specific Actions:**
   - Many `antlr/grammars-v4` files contain Java/C#/JS code inside `@header { ... }`, `@members { ... }`, embedded actions `{ ... }`, or semantic predicates `{ ... }?`.
   - `antlua-antlr` parses and **cleanly ignores** host-language action blocks while surfacing structured `GrammarPortabilityWarning` diagnostics (line/col + rule name) in `grammar.describe()` so agents and users know immediately whether a grammar is 100% target-neutral or relies on host predicates.
3. **Parsing Engine (`antlua-antlr`):**
   - **Lexer:** Longest-match, first-rule-wins NFA/DFA simulator with explicit mode stack and trivia preservation (`HIDDEN` channel tokens attached to adjacent CST nodes as `leading_trivia` / `trailing_trivia`, never silently discarded).
   - **Parser:** Memoized **Packrat / ALL(\*)-inspired recursive-descent interpreter** with precedence climbing for left-recursive rules, bounded lookahead memo table `(rule_id, token_pos, min_prec)`, and **error recovery** (synchronizing on follow sets so partial/broken source files still produce a usable CST with `ERROR` nodes and diagnostics).
4. **Curated Built-In Grammar Pack:**
   - Bundle a verified set of pure-grammar `.g4` definitions derived from `antlr/grammars-v4` (JSON, SQLite/SQL, CSV, INI/TOML, Arithmetic/Expr, JavaScript/TypeScript subset, Python-style indent-free/brace subset, C-like subset, GraphQL, CSS, DOT/Graphviz, S-Expressions) so users and E2E demos can start immediately with zero setup, while still allowing arbitrary custom `.g4` upload/paste.

---

## 3. System Architecture & Dual-Mode Data Flow

Following `Tools/docs/rust-wasm-pwa-cli-best-practices.md`, AntLua ships **one Rust engine** and **one React/TypeScript/Monaco web studio** compiled into two distribution modes:

| Mode | Distribution | Engine & Capabilities |
| --- | --- | --- |
| **Standalone PWA (`https://antlua.cognotik.com`)** | Static S3 + CloudFront PWA (`dist/`) with Workbox SW precaching `antlua.wasm` | 100% offline execution inside a **dedicated Web Worker** (`antlua.wasm`): paste/drop `.g4` grammars, source inputs, and Lua 5.4 scripts; live Parse Tree Explorer; structural query tester; source-range diff preview with re-parse validation; downloadable `.antlua.lua` tool bundles; automatic pairing with a local `antlua serve` daemon on `http://127.0.0.1:7895` if running. |
| **Local Rust Host (`antlua`)** | Single self-contained native binary (`antlua serve`, `antlua run`, `antlua parse`, `antlua describe`, `antlua query`, `antlua mcp`, `antlua tools`) embedding `dist-server/` via `build.rs` | Full filesystem & `.gitignore`-aware repository scanning (`ignore` + `rayon` parallel parsing across thousands of files), `--in-place` atomic file patching with `--check` CI gating, persistent `.antlua/tools/` script library, stdin/stdout Unix piping, and **MCP stdio server** (`antlua mcp`) for direct coding-agent integration. |

### End-to-End Pipeline

```text
  Grammar (.g4) ──▶ [1. antlua-antlr: Compile & Reflect] ──▶ GrammarSpec (JSON / grammar.describe())
                                    │
                                    ▼
  Input Source  ──▶ [2. antlua-antlr: Lex + Parse]       ──▶ Lossless ParseTree (CST + Trivia + Spans)
                                    │
                                    ▼
  Lua 5.4 Script ─▶ [3. antlua-lua (piccolo) +           ──▶ Emitted Records (JSON / NDJSON / Table)
                     antlua-query (Rust matcher)]        ──▶ EditPlan (byte-range replace/insert/delete)
                                    │
                                    ▼
                    [4. antlua-edit: Validate & Apply]   ──▶ Patched Source + Unified Diff + Re-parse Check
```

---

## 4. Cargo Workspace & Crate Topology

Strict crate boundaries enforce portability with **zero `#[cfg(target_arch = "wasm32")]` gates** in core logic:

```text
antlua/
├── Cargo.toml                  # Workspace root (resolver = "2", edition = "2021")
├── Cargo.lock
├── package.json                # Root-level Vite 6 + React 19 + TS 5.8 + Tailwind v4 + Monaco
├── vite.config.ts              # Dual-mode: dist/ (PWA + SW) vs dist-server/ (embedded, no SW)
├── index.html
├── public/
│   ├── antlua.wasm             # Compiled from crates/antlua-wasm (--profile wasm-release)
│   └── logo.svg
├── src/                        # React 19 + Monaco Studio UI + Web Worker WASM client
│   ├── main.tsx                # Explicit registerSW() (aliased to pwa-noop.ts in server mode)
│   ├── pwa-noop.ts
│   ├── engine/
│   │   ├── types.ts            # Shared EngineClient interface & DTOs
│   │   ├── wasmBridge.ts       # Raw C-ABI WASM loader (instantiateStreaming + fromBytes)
│   │   ├── wasm.worker.ts      # Module Web Worker running antlua.wasm off main thread
│   │   ├── wasmClient.ts       # Standalone WASM EngineClient (backed by Worker)
│   │   ├── localClient.ts      # Paired/Embedded Axum HTTP + SSE EngineClient
│   │   └── client.ts           # Tri-mode resolver (server -> 900ms 127.0.0.1 probe -> WASM)
│   └── components/             # 4-pane workbench (Grammar, Input+CST, Lua+Query, Output+Diff)
├── crates/
│   ├── antlua-core/            # Pure sync domain types: Span, Token, ParseTree, GrammarSpec, EditOp, Report
│   ├── antlua-antlr/           # Pure-Rust .g4 parser, left-rec rewriter, lexer, memoized parser, built-in pack
│   ├── antlua-query/           # Pure-Rust S-expression structural matcher over ParseTree
│   ├── antlua-edit/            # Pure-Rust source-range edit validator, applier, unified diff, re-parse verifier
│   ├── antlua-lua/             # Pure-Rust sandboxed piccolo Lua 5.4 runtime + antlua stdlib + fuel/mem budgets
│   ├── antlua-wasm/            # cdylib + rlib raw C-ABI linear-memory bridge (zero wasm-bindgen)
│   └── antlua-cli/             # clap CLI + axum 0.8 server + build.rs (dist-server/) + rayon repo walk + MCP
├── grammars/                   # Curated built-in pure .g4 grammar pack + golden test fixtures
├── scripts/
│   ├── check.mjs               # Fail-at-end unified quality gate (Rust + WASM parity + Web + CLI)
│   └── build-wasm.mjs          # Builds antlua-wasm (--profile wasm-release), optional wasm-opt, copies to public/
├── e2e/                        # @cognotik/e2e-demo-kit narrated Playwright demo series
├── terraform/                  # S3 + CloudFront OAC + ACM + Route53 + CSP ('wasm-unsafe-eval') + remote state
├── .github/workflows/
│   ├── ci.yml                  # Cross-platform Rust + WASM parity + Web + Embedded-UI CLI
│   └── release.yml             # 5-target native binaries (with embedded dist-server/) + SHA256SUMS.txt
├── entry.json                  # Cognotik Tools portal catalog entry
├── COGNOTIK.md
├── README.md
├── logo.svg
├── model.js                    # Three.js workbench model for Tools portal
├── theme.themecad.js           # 13 WCAG-verified ThemeCAD themes
├── validate.sh
├── fixup.sh
├── deploy.sh
└── install.sh
```

### Root `Cargo.toml` Profiles & Lints

```toml
[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.package]
edition = "2021"
version = "0.1.0"
license = "MIT OR Apache-2.0"

[workspace.lints.clippy]
all = { level = "warn", priority = -1 }
pedantic = { level = "warn", priority = -1 }

[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
strip = "symbols"

[profile.wasm-release]
inherits = "release"
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

---

## 5. Core Engine Specifications

### 5.1 Arena-Indexed Lossless Parse Tree (`antlua-core`)

To avoid deep recursive heap allocations and make both Rust traversal and Lua userdata handles O(1) and `Copy`:

```rust
pub type NodeId = u32;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Span {
    pub start_byte: u32,
    pub end_byte: u32,
    pub start_line: u32,   // 1-based
    pub start_col: u32,    // 1-based UTF-8 char column
    pub end_line: u32,
    pub end_col: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParseNode {
    pub id: NodeId,
    pub kind: NodeKind,              // Rule { rule_id, alt_label } | Token { token_type } | Error
    pub type_name: String,           // Rule name, alt label, or token name
    pub field_name: Option<String>,  // From ANTLR element labels (e.g., `left=expr`)
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub span: Span,
    pub leading_trivia: Vec<Token>,  // Preserved HIDDEN channel tokens (comments, whitespace)
    pub trailing_trivia: Vec<Token>,
}

pub struct ParseTree {
    pub source: String,
    pub root: NodeId,
    pub nodes: Vec<ParseNode>,
    pub diagnostics: Vec<ParseDiagnostic>,
}
```

### 5.2 Grammar Reflection (`grammar.describe()`)

Calling `grammar.describe()` (via CLI, MCP, WASM, or Lua) returns a compact, agent-optimized `GrammarSpec` JSON document:

- `name`: Grammar name and kind (`combined` | `split`).
- `entry_rule`: Default start rule (first parser rule, overridable via `--rule`).
- `rules[]`: Each rule's name, whether it is left-recursive, its labeled alternatives (`# AddExpr`), child rule/token references, and named fields (`left`, `op`, `right`).
- `tokens[]`: Token names, literal forms (`'function'`), channels (`DEFAULT` / `HIDDEN` / `SKIP`), and modes.
- `portability_warnings[]`: Any skipped `@members` / semantic predicates `{...}?` with source spans.
- `compact_bnf`: A cleaned, token-efficient EBNF summary ideal for LLM context windows.

### 5.3 Host-Side Structural Query Engine (`antlua-query`)

Implements a concise S-expression structural query language directly over `ParseTree` in pure Rust:

```scheme
(functionDecl
  name: (ID) @fn_name
  params: (paramList) @params
  (#match? @fn_name "^legacy_"))
```

Supported primitives:
- Rule & token matching: `(ruleName ...)` and `(TOKEN_NAME)`.
- Alternative label matching: `(expr#AddExpr ...)`.
- Field constraints: `fieldName: (childRule)`.
- Named captures: `@capture_name`.
- Wildcard `_` and descendant anchor `..`.
- Built-in predicates: `#eq?`, `#not-eq?`, `#match?`, `#not-match?`, `#has-child?`.

Because `antlua-query` executes in Rust over the flat `ParseTree.nodes` arena, scanning tens of thousands of nodes takes microseconds and crosses into Lua **only for matched captures**.

### 5.4 Source-Range Edit Engine (`antlua-edit`)

- **Operations:** `Replace { span, text }`, `InsertBefore { byte_offset, text }`, `InsertAfter { byte_offset, text }`, `Delete { span }`.
- **Conflict Detection:** Sorts edits by `(start_byte, end_byte)` and rejects overlapping non-identical replacements with a clear `EditConflictError` (reporting both conflicting spans and labels).
- **Deterministic Application:** Applies validated edits from highest byte offset to lowest so earlier offsets remain invariant.
- **Unified Diff & Re-Parse Validation:** Emits standard unified diff hunks (`--- a/file`, `+++ b/file`) and optionally re-parses the resulting text with the active `.g4` grammar, reporting `reparse_ok: bool` and any newly introduced syntax errors (fail-closed validation for agent-generated rewrites!).

---

## 6. Sandboxed Lua 5.4 API & Rewriting Combinators

Every Lua script runs in a fresh, isolated `piccolo` Lua 5.4 state with **no `io`, `os`, `package`, `dofile`, `loadfile`, or `debug` globals**, bounded by configurable `ExecutionBudget` defaults:

| Resource | Default PWA Limit | Default CLI Limit | Configurable Flag |
| --- | --- | --- | --- |
| Instruction Fuel | `2_000_000` ops | `20_000_000` ops | `--max-fuel` |
| VM Heap Memory | `16 MiB` | `128 MiB` | `--max-mem-mb` |
| Max Emitted Records | `10_000` | `100_000` | `--max-emits` |
| Max Source Edits | `5_000` | `50_000` | `--max-edits` |

### 6.1 Canonical Lua Globals & Node Methods

| Global / Method | Signature | Description |
| --- | --- | --- |
| `grammar:describe()` | `-> table` | Returns grammar metadata (rules, tokens, fields, entry rule). |
| `grammar:rule(name)` | `-> table \| nil` | Returns metadata for a single parser/lexer rule. |
| `tree:root()` | `-> Node` | Returns the root CST node. |
| `tree:source()` | `-> string` | Returns the full input source text. |
| `tree:diagnostics()` | `-> table[]` | Returns syntax error diagnostics from parsing. |
| `tree:query(pattern [, cb])` | `-> Match[] \| nil` | Runs Rust-side `antlua-query`; invokes `cb(match)` per match (preferred for large files) or returns a list of capture tables. |
| `tree:walk(visitor)` | `-> nil` | Pre/post-order walk. Accepts `function(node)` or `{ enter = fn, leave = fn, [ruleName] = fn }` (returning `false` prunes subtree). |
| `node:type()` | `-> string` | Rule name, `#AltLabel`, or token name. |
| `node:field_name()` | `-> string \| nil` | Element label if assigned in `.g4`. |
| `node:text()` | `-> string` | Exact source slice for this node. |
| `node:span()` | `-> { start_byte, end_byte, start_line, start_col, end_line, end_col }` | Exact source location. |
| `node:parent()` / `node:children()` / `node:child(i)` / `node:field(name)` / `node:fields(name)` | `-> Node \| Node[] \| nil` | O(1) CST navigation. |
| `node:trivia()` | `-> { leading = {...}, trailing = {...} }` | Access hidden-channel comments/whitespace. |
| `edits:replace(node, text)` | `-> nil` | Queue a source-range replacement for `node`'s span. |
| `edits:insert_before(node, text)` / `edits:insert_after(node, text)` | `-> nil` | Queue an insertion anchored to `node`. |
| `edits:delete(node)` | `-> nil` | Queue deletion of `node`'s span. |
| `emit(value)` | `-> nil` | Append a structured Lua table/primitive to the JSON/NDJSON output stream. |
| `log(msg)` | `-> nil` | Append a diagnostic message (routed to `stderr` in CLI, Console tab in UI). |
| `re.match(pat, s)` / `re.find_all(pat, s)` | `-> table \| nil` | Linear-time Rust `regex` helpers (safe against catastrophic backtracking). |
| `json.encode(v)` / `json.decode(s)` | `-> string \| any` | Fast Rust `serde_json` bridge. |

### 6.2 Built-In Lua Prelude: `rewrite { ... }` Combinator

Preloaded into every Lua state as a tiny pure-Lua stdlib built on top of `tree:query` and `edits:replace` (realizing the hybrid combinator from `idea.md`):

```lua
rewrite {
  query = "(callExpr callee: (ID) @fn args: (argList) @args)",
  where = function(m)
    return m.fn:text() == "legacyApi"
  end,
  replace = function(m)
    return "modernApi(" .. m.args:text() .. ")"
  end,
  target = "args", -- optional: defaults to whole matched root node
}
```

---

## 7. Raw C-ABI WASM & Web Worker Bridge

Following `Tools/docs/rust-wasm-pwa-cli-best-practices.md` §4:

- **`crates/antlua-wasm`** (`crate-type = ["cdylib", "rlib"]`) exports **zero `wasm-bindgen`** and **zero host imports** (verified in CI via `WebAssembly.Module.imports(mod).length === 0`):
  - `antlua_wasm_alloc(len: usize) -> *mut u8`
  - `antlua_wasm_dealloc(ptr: *mut u8, len: usize)`
  - `antlua_wasm_result_ptr() -> *const u8` / `antlua_wasm_result_len() -> usize`
  - `antlua_wasm_error_ptr() -> *const u8` / `antlua_wasm_error_len() -> usize`
  - `antlua_describe_grammar(ptr, len) -> i32` (JSON `{ grammar, lexer_grammar? }` → `GrammarSpec`)
  - `antlua_parse(ptr, len) -> i32` (JSON `{ grammar, input, start_rule? }` → `ParseTree`)
  - `antlua_query(ptr, len) -> i32` (JSON `{ grammar, input, query, start_rule? }` → `Match[]`)
  - `antlua_run(ptr, len) -> i32` (JSON `{ grammar, input, lua, start_rule?, budget?, validate_reparse? }` → `RunReport`)
  - `antlua_list_builtins() -> i32` (returns metadata + sources for the built-in `.g4` pack and starter Lua recipes)
- **Compiled Grammar Caching in WASM:** `antlua-wasm` keeps a small LRU cache (`thread_local!`) keyed by SHA-256 of the `.g4` grammar text so live typing in the Input or Lua editor does not recompile the grammar on every keystroke.
- **Web Worker Execution (`src/engine/wasm.worker.ts`):** All WASM calls in the browser execute inside a dedicated module Web Worker using `WebAssembly.instantiateStreaming` (with `res.clone()` → `arrayBuffer()` fallback). If a script ever stalls or the user cancels a run, the UI stays 60 fps responsive and can terminate+respawn the Worker cleanly.
- **Node/Vitest Parity (`fromBytes`):** `AntluaWasmBridge.fromBytes(fs.readFileSync('public/antlua.wasm'))` runs identical test vectors against both native `antlua-core`+`antlua-lua` and `antlua.wasm`.

---

## 8. CLI, Local Axum Server, MCP Server & Tool Cache

### 8.1 CLI Subcommands (`crates/antlua-cli`, binary `antlua`)

| Command | Purpose | Key Flags |
| --- | --- | --- |
| `antlua describe` | Inspect a `.g4` grammar (`GrammarSpec` JSON or compact BNF) | `-g/--grammar <path\|builtin>`, `--format json\|bnf`, `--json` |
| `antlua parse` | Parse input file or stdin (`-`) into CST JSON or S-expr tree | `-g/--grammar`, `-r/--rule`, `--format json\|sexpr\|tree`, `--trivia` |
| `antlua query` | Run a Rust-side S-expression structural query across files | `-g/--grammar`, `-q/--query <sexpr>`, `[paths...]`, `--json` |
| `antlua run` | Execute a Lua 5.4 script over input file(s) or a whole repo | `-g/--grammar`, `-s/--script <path>` or `-e/--eval <lua>`, `[paths...]`, `--in-place`, `--diff`, `--validate-reparse`, `--check`, `--json`, `--max-fuel`, `--jobs` |
| `antlua serve` | Launch local Axum 0.8 HTTP + SSE studio with embedded UI | `--host 127.0.0.1`, `--port 7895`, `--open`, `--workspace <dir>` |
| `antlua mcp` | Start a stdio **Model Context Protocol (MCP)** server for coding agents | `--workspace <dir>`, `--max-fuel` |
| `antlua tools` | Manage saved reusable `.antlua.lua` tools (`list`, `save`, `run`, `test`) | `--dir .antlua/tools` |
| `antlua completions` / `manpage` | Generate shell completions (`clap_complete`) and manpages (`clap_mangen`) | `bash\|zsh\|fish\|powershell` |

**Unix & Exit Code Contract:**
- `stdout` = data only (emitted JSON/NDJSON, patched source, or unified diff); `stderr` = `tracing` logs (`RUST_LOG`, default `warn`) and Lua `log(...)` messages.
- Exit codes: `0` success, `1` domain failure (syntax error with `--strict`, Lua error, re-parse validation failure, or `--check` diff detected), `2` CLI usage / I/O error.

### 8.2 Native Agent & MCP Integration (`antlua mcp`)

Exposes 5 focused MCP tools over JSON-RPC stdio so any coding agent can manufacture and run structural analyses without reading raw files into its context window:

1. `antlua_describe_grammar(grammar)` → returns compact BNF + rules/fields/tokens + portability warnings.
2. `antlua_parse_sample(grammar, sample_input, max_depth?)` → returns a representative parse tree snippet so the agent sees exact node types and field names.
3. `antlua_query_repo(grammar, query, glob_paths)` → runs fast Rust-side structural matching across the workspace and returns compact `{ file, span, captures }` hits.
4. `antlua_run_lua(grammar, lua_script, glob_paths, apply_edits?, validate_reparse?)` → executes a sandboxed Lua 5.4 analyzer/rewriter across the workspace and returns emitted records, unified diff, and re-parse validation status.
5. `antlua_save_tool(name, grammar, lua_script, description, test_fixture?)` → persists a verified analysis/rewrite into `.antlua/tools/<name>.antlua.lua` for reuse.

### 8.3 Embedded Web UI (`build.rs`) & Axum Local Server

- `crates/antlua-cli/build.rs` walks `ANTLUA_DIST_DIR` (default `../../dist-server`), emits `cargo:rerun-if-changed` per file, and generates `$OUT_DIR/antlua_assets.rs` using `include_bytes!`.
- Returns **`503 Service Unavailable`** with `npm run build:server` instructions if built without `dist-server/`.
- Axum 0.8 exposes `/api/v1/health`, `/api/v1/describe`, `/api/v1/parse`, `/api/v1/query`, `/api/v1/run`, `/api/v1/repo/run` (SSE progress stream), and `/api/v1/tools`, with `CorsLayer` enabled for localhost PWA pairing.

---

## 9. Interactive Studio UI & Dual-Mode PWA

Built with **React 19 + TypeScript 5.8 + Vite 6 + Tailwind CSS v4 + Monaco Editor + ThemeCAD** (13 WCAG-verified themes).

### 9.1 Four-Pane Workbench Layout

1. **Top Navigation Bar (`<header>`):**
   - AntLua emblem (`logo.svg`), **Built-in Example / Grammar Selector** (one-click switch between JSON, SQL, Expression, JS-subset, GraphQL, Custom `.g4`), **Run (`Ctrl+Enter`)** button, **Backend Status Pill** (`Standalone WASM` | `Paired Local CLI :7895` | `Local Studio`), ThemeCAD selector, PWA Install button, **Docs / Agent Kit** menu, and standard `<dialog>` About modal (with log-level control + Copy Diagnostics).
2. **Grammar Pane (`.g4`):**
   - Monaco editor for the active `.g4` grammar (with split lexer/parser tab toggle when `tokenVocab` is used).
   - Live **Grammar Inspector** tab showing rules, labeled alternatives, field names, tokens, and any portability warnings.
3. **Input & Parse Tree Pane:**
   - Monaco editor for input source (or workspace file picker when connected to `antlua serve`).
   - Interactive **CST Parse Tree Explorer**: clicking any node highlights its exact span in the input editor, displays `node:type()`, `node:field_name()`, hidden trivia, and offers a one-click **"Copy Query Selector"** button.
4. **Lua 5.4 Script & Query Pane:**
   - Monaco Lua editor with custom `antlua` completions (`tree:query`, `tree:walk`, `edits:replace`, `rewrite`, `emit`, `re`), recipe picker, and fuel/memory budget controls.
   - Quick **Query Scratchpad** tab for testing S-expression patterns live before wiring them into Lua.
5. **Output & Diff Pane:**
   - **Emitted Data** (JSON / Table / NDJSON with copy & download).
   - **Source Diff & Patched Preview** (side-by-side Monaco diff editor + green/red **Re-parse Validated** badge).
   - **Diagnostics & Telemetry** (parse errors, Lua `log()` output, parse ms, Lua fuel used / budget, nodes visited, edits count).

### 9.2 Dual-Mode Vite & PWA Contract

- `npm run build` → `dist/`: `vite-plugin-pwa` (`registerType: "autoUpdate"`), Workbox precaching `**/*.{js,css,html,svg,png,wasm}` (`maximumFileSizeToCacheInBytes: 16 * 1024 * 1024`, `globIgnores: ["demos/**"]`, `navigateFallbackDenylist: [/^\/demos\//, /^\/api\//]`).
- `npm run build:server` → `dist-server/`: `VITE_ANTLUA_MODE="server"`, `VitePWA` disabled, `virtual:pwa-register` aliased to `src/pwa-noop.ts`, explicit `registerSW()` call in `src/main.tsx`.
- Tri-mode runtime resolver in `src/engine/client.ts`: `server` → `900 ms` `AbortController` probe to `http://127.0.0.1:7895/api/v1/health` (on localhost or `?backend=local`) → offline Worker `antlua.wasm`.

---

## 10. Quality Gates, Parity Testing, CI/CD & Deployment

- **Unified `scripts/check.mjs` (never hardcodes `--offline`):**
  1. `cargo fmt --all -- --check` & `cargo clippy --workspace --all-targets -- -D warnings`.
  2. `cargo test --workspace` (unit tests + `proptest` grammar/edit property tests + golden `grammars-v4` corpus tests).
  3. `node scripts/build-wasm.mjs` (`cargo build --profile wasm-release --target wasm32-unknown-unknown -p antlua-wasm`, optional `wasm-opt -Oz`, copy to `public/antlua.wasm`).
  4. `npm run typecheck` & `npm run test` (Vitest suite including `src/engine/wasmBridge.test.ts` asserting **zero WASM host imports** and **bit-for-bit parity** between `antlua.wasm` and native `antlua run`).
  5. `npm run build` (`dist/`) & `npm run build:server` (`dist-server/`).
  6. `ANTLUA_DIST_DIR=./dist-server cargo build --release -p antlua-cli` + smoke test (`antlua --help`, `antlua describe -g json --json`).
  7. `sh -n install.sh` & `bash -n validate.sh fixup.sh deploy.sh` + ThemeCAD `inspect --strict`.
- **CI (`.github/workflows/ci.yml`):** Cross-platform matrix (`ubuntu-latest`, `macos-latest`, `windows-latest`) running `node scripts/check.mjs`.
- **Releases (`.github/workflows/release.yml`):** 5-target matrix (`x86_64`/`aarch64` Linux, `aarch64`/`x86_64` macOS, `x86_64` Windows) building `dist-server/` before Cargo, generating completions/manpages + `SHA256SUMS.txt` + `install.sh` (fail-closed checksum verification).
- **Terraform & `deploy.sh`:**
  - Remote S3 state in `cognotik-terraform-state` (`use_lockfile = true`).
  - Domain: `https://antlua.cognotik.com/`.
  - CSP: `script-src 'self' 'wasm-unsafe-eval'; worker-src 'self' blob:; frame-ancestors 'self' https://*.cognotik.com`.
  - Explicit `aws s3 cp public/antlua.wasm s3://$S3_BUCKET/antlua.wasm --content-type "application/wasm" --cache-control "no-cache"` and `install.sh` upload, immutable `dist/assets/*`, CloudFront `/*` invalidation.
- **Narrated E2E Demo Series (`e2e/`):** `@cognotik/e2e-demo-kit` episodes covering: (1) grammar inspection & parse tree exploration, (2) structural S-expression querying, (3) Lua 5.4 analysis & `emit()`, (4) `rewrite {}` source edits with re-parse validation, and (5) CLI + `antlua mcp` workflow.

---

## 11. Phased Implementation Roadmap

### Phase 1 — Core Engine & Grammar Interpreter (`antlua-core`, `antlua-antlr`)
- Scaffold Cargo workspace (`Cargo.toml`, profiles, lints) and root `Tools/` portal files (`entry.json`, `validate.sh`, `fixup.sh`, `logo.svg`, `model.js`).
- Implement `ParseTree`, `Span`, `GrammarSpec`, and diagnostics in `antlua-core`.
- Build `.g4` grammar parser, left-recursion rewriter, lexer automaton (modes, fragments, channels, skip), memoized parser with error recovery, and `grammar.describe()`.
- Add built-in `.g4` pack (JSON, Expr, SQLite, CSV, JS-subset, GraphQL) with golden parse-tree tests.

### Phase 2 — Query, Edit & Sandboxed Lua 5.4 (`antlua-query`, `antlua-edit`, `antlua-lua`)
- Implement `antlua-query` S-expression matcher with captures, field constraints, and predicates.
- Implement `antlua-edit` conflict-checked range applier, unified diff generator, and re-parse validator.
- Integrate `piccolo` Lua 5.4 VM with strict fuel + memory budgets, safe `re` / `json` helpers, host bindings (`grammar`, `tree`, `node`, `edits`, `emit`, `log`), and the `rewrite {}` prelude.
- Add sandbox adversarial tests (infinite loops, memory bombs, catastrophic regex inputs, overlapping edits).

### Phase 3 — Raw WASM Bridge & Parity Tests (`antlua-wasm`)
- Implement raw C-ABI linear-memory exports and SHA-256 compiled-grammar LRU cache.
- Add `scripts/build-wasm.mjs` and Vitest parity suite verifying zero WASM imports and native-vs-WASM equivalence.

### Phase 4 — CLI, Embedded Axum Server & MCP (`antlua-cli`)
- Implement `clap` subcommands (`describe`, `parse`, `query`, `run`, `serve`, `mcp`, `tools`, completions/manpage).
- Add `rayon` + `ignore` parallel repository runner and `--in-place` / `--check` / `--validate-reparse` workflows.
- Add zero-dep `build.rs` embedding `dist-server/` and Axum 0.8 `/api/v1/*` + SSE routes.

### Phase 5 — Interactive Studio PWA & Web Worker UI (`src/`)
- Scaffold root Vite 6 + React 19 + TS 5.8 + Tailwind v4 + Monaco + ThemeCAD with dual `dist/` and `dist-server/` builds.
- Wire `wasm.worker.ts` and tri-mode `client.ts` (`server` → `127.0.0.1:7895` auto-pair → offline WASM).
- Build the 4-pane workbench: Grammar + Inspector, Input + synced CST Explorer, Lua + Query Scratchpad, Output + Monaco Diff + Re-parse Badge + Telemetry.

### Phase 6 — Release Pipeline, Terraform, Portal Integration & E2E Demos
- Write `install.sh` (fail-closed `SHA256SUMS.txt`), `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `terraform/` (remote state), and `deploy.sh`.
- Author `@cognotik/e2e-demo-kit` narrated demo episodes under `e2e/` and register `antlua` in `Tools/.gitmodules` and `Tools/deploy-all.sh`.
