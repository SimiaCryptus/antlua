# AntLua — Domain Model & Algorithm Specification

This document specifies AntLua's core data model, parsing algorithms, query matching semantics, sandboxed Lua execution model, and source-edit invariants independently of UI or deployment details.

---

## 1. End-to-End Processing Pipeline

```mermaid
flowchart LR
    G4["ANTLR4 Grammar (.g4)"] --> Compile["Grammar Compiler\n(Meta-Parser + Left-Rec Analysis)"]
    Compile --> Spec["GrammarSpec\n(Reflection & Compact BNF)"]
    Compile --> Engine["Runtime Lexer & Parser"]
    Src["UTF-8 Source Input"] --> Engine
    Engine --> CST["Lossless ParseTree (CST)\n+ Trivia & Diagnostics"]
    CST --> Query["S-Expression Query Engine"]
    CST --> LuaVM["Sandboxed Lua 5.4 VM\n(Fuel & Memory Metered)"]
    Query --> LuaVM
    LuaVM --> Emit["Emitted JSON Records + Logs"]
    LuaVM --> Plan["EditPlan (Byte-Span Ops)"]
    Plan --> Apply["Overlap Check & Reverse Apply"]
    Apply --> Diff["Patched Source + Unified Diff"]
    Diff -. "optional re-parse" .-> Engine
```

---

## 2. Core Domain Entities

### 2.1 `Span` and `LineIndex`

Every token, CST node, and diagnostic carries an exact `Span`:

- `start_byte`, `end_byte`: UTF-8 byte offsets into the immutable `source` string (`0 <= start_byte <= end_byte <= source.len()`), guaranteed to lie on UTF-8 scalar boundaries.
- `start_line`, `start_col`, `end_line`, `end_col`: 1-based line and Unicode scalar column coordinates.

`LineIndex` precomputes newline byte offsets in $O(N)$ time and resolves any byte offset to `(line, col)` via binary search in $O(\log L)$ time, where $L$ is the number of lines.

### 2.2 Lossless Concrete Syntax Tree (`ParseTree`)

A `ParseTree` is stored as a flat arena (`nodes: Vec<ParseNode>`) indexed by `NodeId` (`u32`):

- **Node Kinds:**
  - `Rule { rule_name, alt_label }`: An interior parser rule invocation, optionally tagged with an ANTLR4 `#altLabel`.
  - `Token { token_name }`: A leaf terminal token matched by the lexer.
  - `Error`: A recovery node emitted when syntax errors occur.
- **Named Fields:** ANTLR4 element labels (`name=ID`, `args+=expr`) are preserved as `field_name: Option<String>` on child nodes.
- **Trivia Preservation:** Tokens routed to `channel(HIDDEN)` or custom channels (comments, whitespace) are attached as `leading_trivia` and `trailing_trivia` rather than discarded, enabling lossless formatting inspection and exact byte-span rewriting.
- **Zero-Copy Text:** `tree.text(id)` slices `source[start_byte..end_byte]` directly without duplicating strings per node.

---

## 3. Runtime ANTLR4 Interpreter

Unlike traditional ANTLR4 workflows that generate target-language parser code via a JVM tool, AntLua compiles `.g4` grammars at runtime into an in-memory grammar representation (`CompiledGrammar`).

### 3.1 Lexer Semantics

- **Longest-Match First (Maximal Munch):** At each byte offset in the current lexer mode, all non-fragment rules active in that mode are evaluated; the rule matching the longest prefix wins. Ties break by declaration order in the `.g4` file (matching ANTLR4 semantics).
- **Modes & Commands:** Supports `-> skip`, `-> channel(HIDDEN)`, `-> channel(NAME)`, `-> pushMode(M)`, `-> popMode`, and `-> mode(M)`.
- **Fragments:** `fragment` rules inline into enclosing lexer rules without emitting standalone tokens.
- **Implicit Literals:** String literals referenced inside parser rules (e.g., `'function'`, `'+'`) are automatically synthesized into high-priority lexer rules.

### 3.2 Parser Semantics & Left-Recursion Handling

- **Recursive Descent with Memoized Backtracking:** Parser alternatives are evaluated in declaration order with bounded backtracking and structured error diagnostics on failure.
- **Direct Left-Recursion (Precedence Climbing):** Rules of the form `expr : expr '*' expr | expr '+' expr | INT` are detected during grammar compilation (`left_recursive: true`). Each left-recursive alternative receives a precedence level derived from its declaration order (earlier alternatives bind tighter), and right-associativity is honored when `<assoc=right>` is specified.
- **Portability Warnings:** Target-language constructs (`@header`, `@members`, embedded `{ ... }` actions, and semantic predicates `{ ... }?`) are stripped safely and reported as structured `PortabilityWarning` entries rather than crashing compilation.

---

## 4. S-Expression Structural Query Engine

Queries compile to a tree of `NodePattern` nodes with optional `field`, `type_filter`, ordered child sub-patterns, `@capture` bindings, and post-match predicates.

- **Traversal:** Every node in `tree.nodes` is tested as a candidate root in $O(|V| \cdot |P|)$ worst-case time (typically near-linear because type/field checks fail in $O(1)$).
- **Type Matching:** A pattern type `T` matches a node if `T == "_"`, `node.type_name == T`, `rule_name == T`, `alt_label == Some(T)`, or `T == "rule_name#alt_label"`.
- **Ordered Subsequence Child Matching:** Child sub-patterns match a strictly increasing subsequence of `node.children`, allowing patterns to match relevant fields without enumerating punctuation tokens.
- **Predicates:** Evaluated after structural matching succeeds on captured node text (`#eq?`, `#not-eq?`, `#match?`, `#not-match?`) or direct child types (`#has-child?`).

---

## 5. Sandboxed Lua 5.4 Execution Model

User and agent scripts execute inside `piccolo`, a pure-Rust stackless Lua 5.4 VM initialized with `Lua::core()` (no OS, I/O, filesystem, network, or dynamic library loading).

- **Cooperative Fuel Metering:** Execution steps in slices of at most `8,192` fuel units. Host calls such as `tree:query(...)` also deduct fuel proportional to tree size (`clamp(nodes.len(), 1, 50_000)`), preventing DoS via repeated full-tree scans.
- **Memory & Output Caps:** After each slice, `lua.total_memory()` is checked against `max_memory_bytes` (default `16 MiB`). `emit(...)` and `edits:*` enforce `max_emits` (default `10,000`) and `max_edits` (default `5,000`).
- **Determinism:** Given identical grammar, input, script, and budget, native Rust and WebAssembly runs produce identical `emitted`, `edits`, `diff`, and `reparse_ok` results.

---

## 6. Validated Source-Range Editing Invariants

Source edits are represented as byte-range operations (`Replace`, `InsertBefore`, `InsertAfter`, `Delete`) rather than AST pretty-printing, guaranteeing that untouched comments, whitespace, and formatting are preserved byte-for-byte.

### Invariants Enforced by `antlua-edit`

1. **Bounds Safety:** Every edit satisfies `start_byte <= end_byte <= source.len()`.
2. **UTF-8 Boundary Safety:** Both `start_byte` and `end_byte` must satisfy `source.is_char_boundary(...)`.
3. **Non-Overlap:** Normalized edits are sorted by `(start, end, insertion_order)`; any adjacent pair with `a.end > b.start` is rejected atomically with `EditError::Overlap` before mutating text.
4. **Reverse Application:** Edits are applied from highest byte offset to lowest so earlier byte offsets remain exact throughout application.
5. **Re-Parse Verification:** When `validate_reparse` is enabled (the default), the patched string is re-parsed using the same compiled grammar and start rule. Any `error`-severity diagnostic sets `reparse_ok = false` and blocks `--in-place` writes.
6. **Unified Diff:** Computed via pure-Rust LCS line diff with 3 lines of context (falling back to a single full-replace hunk when $N \times M > 2{,}000{,}000$ to bound memory and latency).
