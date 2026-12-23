# AntLua

> **Formal ANTLR4 grammars + sandboxed Lua 5.4 as a universal structural analysis and rewriting engine.**

AntLua compiles target-neutral ANTLR4 (`.g4`) grammars at runtime in pure Rust and WebAssembly—requiring no JVM and no per-grammar code generation—and exposes the resulting lossless Concrete Syntax Tree (CST) to a fuel-metered **Lua 5.4** VM (`piccolo`).

## Core Capabilities

- **Grammar Reflection (`grammar.describe()`):** Compact BNF, rule lists, left-recursion markers, named fields, token channels, and portability warnings.
- **Fast Host-Side Queries (`tree:query(...)`):** Rust-side S-expression structural matching with field constraints, captures, and predicates.
- **Sandboxed Lua 5.4 (`antlua-lua`):** Fuel-metered, memory-bounded execution with zero OS/IO/network access and a built-in `rewrite { query, where, replace }` combinator.
- **Validated Source-Range Edits (`antlua-edit`):** Exact byte-span replacements preserving untouched comments and formatting, with unified diffs and optional grammar re-parse verification.
- **Dual-Mode Distribution:** Offline WASM Web Worker PWA + single-binary native CLI (`antlua run`, `antlua serve`, `antlua mcp`).
