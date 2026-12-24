# AntLua — System & Crate Architecture

AntLua follows the Cognotik **Hybrid Studio (Rust + Raw C-ABI WASM + Dual-Mode PWA + Single-Binary CLI)** pattern: all domain logic lives in pure, synchronous Rust crates that compile identically to native binaries and `wasm32-unknown-unknown` with zero `wasm-bindgen` glue.

---

## 1. Seven-Crate Rust Workspace

```text
Cargo.toml
crates/
├── antlua-core/     # Pure sync domain types: Span, LineIndex, ParseTree, GrammarSpec, EditOp, RunReport
├── antlua-antlr/    # Runtime .g4 meta-parser, lexer/parser interpreter, left-recursion climbing, 5 builtins
├── antlua-query/    # S-expression structural query compiler & matcher with regex/field/child predicates
├── antlua-edit/     # Non-overlapping UTF-8 byte-span patcher, LCS unified diff, re-parse validator
├── antlua-lua/      # Pure-Rust piccolo Lua 5.4 VM, ANTLUA_PRELUDE, fuel/memory budgeting
├── antlua-wasm/     # cdylib + rlib targeting wasm32-unknown-unknown via raw C-ABI linear memory
└── antlua-cli/      # Single-binary clap CLI, Axum 0.8 local studio server, stdio MCP server, build.rs asset embedder
```

### Portability Boundary

- **WASM-safe pure crates (`antlua-core`, `antlua-antlr`, `antlua-query`, `antlua-edit`, `antlua-lua`):** Zero `tokio`, zero `std::fs`, zero network I/O, zero `#[cfg(target_arch = "wasm32")]` gates.
- **Native-only crate (`antlua-cli`):** Adds `clap`, `tokio`, `axum`, `tower-http`, `rayon`, `walkdir`, `tracing-subscriber`, and `build.rs` (which embeds `dist-server/` via `include_bytes!`).

---

## 2. Raw C-ABI WebAssembly Bridge (`antlua.wasm`)

`crates/antlua-wasm` compiles directly with `cargo build --target wasm32-unknown-unknown --profile wasm-release` (`opt-level = "z"`, `lto = true`, `panic = "abort"`, `strip = true`) and exports a minimal C-ABI:

| Exported Symbol            | Role                                                                |
| :------------------------- | :------------------------------------------------------------------ |
| `antlua_wasm_alloc(len)`   | Allocate `len` bytes in WASM linear memory                          |
| `antlua_wasm_dealloc(p,l)` | Free previously allocated input buffer                              |
| `antlua_wasm_result_ptr()` | Pointer to thread-local UTF-8 JSON result buffer                    |
| `antlua_wasm_result_len()` | Length of result buffer in bytes                                    |
| `antlua_wasm_error_ptr()`  | Pointer to thread-local UTF-8 error message buffer                  |
| `antlua_wasm_error_len()`  | Length of error buffer in bytes                                     |
| `antlua_describe_grammar`  | Compile (LRU-cached up to 16 grammars by SHA-256) & describe `.g4`  |
| `antlua_parse`             | Parse input into `ParseTree` JSON                                   |
| `antlua_query`             | Parse input & evaluate S-expression query                           |
| `antlua_run`               | Parse input, run sandboxed Lua 5.4 script, validate & diff edits    |
| `antlua_list_builtins`     | Return built-in starter grammars & Lua recipes                      |

In the browser (`src/engine/wasmBridge.ts` + `src/engine/wasm.worker.ts`), `antlua.wasm` runs inside a **dedicated Web Worker** so heavy parses or Lua scripts never block the UI thread. In Node.js/Vitest (`src/engine/wasmBridge.test.ts`), `AntLuaWasmBridge.fromBytes(...)` loads the exact same `.wasm` binary for headless parity testing.

---

## 3. Dual-Mode Web Studio (`dist/` vs `dist-server/`)

| Build Command          | Output         | `VITE_ANTLUA_MODE` | Service Worker       | Backend Client                                                        |
| :--------------------- | :------------- | :----------------- | :------------------- | :-------------------------------------------------------------------- |
| `npm run build`        | `dist/`        | `"pwa"`            | Enabled (Workbox)    | `WasmWorkerClient` (auto-pairs with `127.0.0.1:7895` on localhost)    |
| `npm run build:server` | `dist-server/` | `"server"`         | Disabled (`pwa-noop`)| `LocalRustClient` (same-origin `/api/v1/*`)                           |

Both builds emit the compiled HTML documentation (`onboarding.html`, `cli.html`, `model.html`, `format.html`, `architecture.html`, `security.html`) and raw Markdown sources (`*.md`) via `scripts/docs-render.mjs`, so every documentation URL works identically on `https://antlua.cognotik.com/` and inside `antlua serve`.

---

## 4. Workspace UI Architecture

The React 19 + TypeScript + Tailwind v4 studio (`src/`) uses a 4-panel dockable/floating/collapsible workspace (`src/workspace/Workspace.tsx` + `layoutEngine.ts`) with Monaco Editor (`CodeEditor.tsx`), an interactive CST inspector (`ParseTreeView.tsx`), a structured ring-buffer logger (`src/logger.ts`), and accessible `<dialog>` modals for CLI/Agent onboarding (`CliAgentModal.tsx`) and diagnostics (`AboutModal.tsx`).
