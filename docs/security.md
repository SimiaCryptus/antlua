# AntLua — Security, Sandboxing & Privacy

AntLua is designed to execute untrusted or AI-generated structural analysis and refactoring scripts safely in both browser and native CLI/MCP environments.

---

## 1. Local-First Privacy Guarantee

- **Web Studio (`https://antlua.cognotik.com/`):** Runs 100% locally in your browser via WebAssembly (`antlua.wasm`) inside a Web Worker. Grammars, source files, queries, and Lua scripts **never leave your device** and no telemetry or analytics are transmitted.
- **Local CLI (`antlua`):** Operates strictly offline against local files or `stdin`/`stdout`.
- **Optional Local Pairing:** When opened on `localhost` (or with `?backend=local`), the PWA probes `http://127.0.0.1:7895/api/v1/health` to pair with a user-launched `antlua serve` instance. No remote servers are contacted.

---

## 2. Sandboxed Lua 5.4 VM (`antlua-lua`)

Every Lua script runs inside a fresh `piccolo::Lua::core()` instance:

1. **Zero Ambient Capabilities:** `os`, `io`, `file`, `debug`, `package`, `require`, `dofile`, and `loadfile` are absent. Scripts cannot spawn processes, read environment variables, touch the filesystem, or open sockets.
2. **Instruction Fuel Budget:** Execution advances in slices of at most `8,192` fuel units up to `budget.max_fuel` (default `2,000,000` in Studio, `20,000,000` in CLI/MCP). Infinite loops terminate deterministically with `LuaRunError::FuelExceeded`.
3. **Host-Call Fuel Accounting:** Expensive host callbacks (`tree:query`) deduct cooperative fuel proportional to tree size (`clamp(nodes.len(), 1, 50_000)`).
4. **Memory Ceiling:** Total Lua GC heap allocation is checked against `budget.max_memory_bytes` (default `16 MiB`) after every slice, aborting with `LuaRunError::MemoryExceeded` on memory bombs.
5. **Output & Edit Caps:** `emit(...)` is capped at `max_emits` (default `10,000`) and `edits:*` at `max_edits` (default `5,000`).
6. **ReDoS Protection:** `re.match` / `re.find_all` and query `#match?` predicates use Rust's `regex` crate (finite-automaton linear-time engine, immune to catastrophic backtracking).

---

## 3. Source-Edit Safety (`antlua-edit`)

- **Atomic Validation:** All edits are bounds-checked, UTF-8 char-boundary checked, and overlap-checked before any byte is modified.
- **Syntax Guardrail:** Re-parse validation (`validate_reparse: true` by default) rejects edits that introduce syntax errors before `--in-place` writes touch disk.
- **No `eval` / Host Actions:** ANTLR4 embedded target-language actions (`{ ... }`, `@members { ... }`) are never executed—they are stripped during `.g4` compilation and reported as `PortabilityWarning`s.

---

## 4. Native Server & MCP Security (`antlua serve`, `antlua mcp`)

- **Loopback Binding:** `antlua serve` binds to `127.0.0.1:7895` by default. Do not bind `--host 0.0.0.0` on untrusted networks without an authenticating reverse proxy.
- **Saved Tool Path Sanitization:** `antlua_save_tool` and `POST /api/v1/tools` strip all characters outside `[A-Za-z0-9_-]` from tool names before writing into `<workspace>/.antlua/tools/<safe_name>.json`, preventing path traversal.
- **Workspace Scan Bounds:** `POST /api/v1/repo/run` skips `.git`, `node_modules`, `target`, `dist`, and `dist-server` and caps scans at 500 files per request.
- **Fail-Closed Binary Installer:** `install.sh` verifies `SHA256SUMS.txt` before extracting release archives (unless `--skip-verify` is explicitly passed).
