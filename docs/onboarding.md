# AntLua — Agent & Human Onboarding

> **Machine-readable quickstart for AI coding agents and developers.**
> Pipeline: **Input → ANTLR4 (`.g4`) → Lossless Parse Tree (CST) → Sandboxed Lua 5.4 → Structured Output & Validated Source Edits**

AntLua turns any target-neutral ANTLR4 (`.g4`) grammar into a live structural analysis and source-rewriting engine—with **no JVM** and **no per-grammar code generation**. One Rust workspace compiles to:

- **Offline WASM PWA Studio:** `https://antlua.cognotik.com/`
- **Single-Binary Native CLI + Embedded Studio:** `antlua` (`describe`, `parse`, `query`, `run`, `builtins`, `prompt`, `serve`, `mcp`)
- **Stdio MCP Server for Coding Agents:** `antlua mcp --workspace .`

---

## 1. Install the Native CLI

```bash
curl -fsSL https://antlua.cognotik.com/install.sh | sh
antlua --version
```

Or build locally from source:

```bash
./install.sh --local
```

Print a compact, LLM-ready cheatsheet directly from the binary at any time:

```bash
antlua prompt
```

---

## 2. Canonical Agent Loop (Discover → Query → Rewrite → Verify)

When analyzing or refactoring files with a `.g4` grammar (or a built-in grammar: `minijs`, `expr`, `json`, `sql`, `graphql`), follow this four-step loop:

### Step 1 — Reflect the Grammar (Never Guess Rule Names)

```bash
antlua describe -g minijs
antlua describe -g path/to/MyLang.g4 --json
```

`describe` returns every parser rule, left-recursion flag, labeled alternative (`#label`), named field (`name=ID`), token channel, and portability warning.

### Step 2 — Inspect a Sample Parse Tree

```bash
antlua parse -g minijs sample.js --format tree --strict
```

Exit code `0` means valid syntax; exit code `1` under `--strict` means syntax diagnostics were emitted.

### Step 3 — Test a Fast Structural Query (Rust-Side S-Expressions)

```bash
antlua query -g minijs -q '(callExpr callee: (ID) @fn args: (argList) @args (#eq? @fn "legacyFetch"))' sample.js --json
```

### Step 4 — Run a Sandboxed Lua 5.4 Script & Validate Rewrites

```bash
# Preview unified diff + re-parse validation (default: --validate-reparse)
antlua run -g minijs -e '
rewrite {
  query = [[(callExpr callee: (ID) @fn args: (argList) @args (#eq? @fn "legacyFetch"))]],
  replace = function(m)
    emit({ fn = m.fn:text(), line = m.root:span().start_line })
    return "fetchV2(" .. m.args:text() .. ", { retry = 3 })"
  end
}
' sample.js --diff

# Apply edits in-place only if re-parse validation succeeds
antlua run -g minijs -s migrate.lua sample.js --in-place

# CI check mode (exit 1 if edits would change the file)
antlua run -g minijs -s migrate.lua sample.js --check
```

---

## 3. MCP Server Integration (`antlua mcp`)

Configure your IDE or coding agent to launch AntLua over stdio JSON-RPC 2.0:

```json
{
  "mcpServers": {
    "antlua": {
      "command": "antlua",
      "args": ["mcp", "--workspace", "."]
    }
  }
}
```

### Exposed MCP Tools

| Tool                      | Purpose                                                                                             |
| :------------------------ | :-------------------------------------------------------------------------------------------------- |
| `antlua_describe_grammar` | Inspect a `.g4` file, inline grammar, or built-in name (`minijs`, `expr`, `json`, `sql`, `graphql`) |
| `antlua_parse_sample`     | Parse sample text into an indented CST + syntax diagnostics (optional `start_rule`, `max_depth`)    |
| `antlua_query_repo`       | Run an S-expression structural query against inline `input` or workspace `path`                     |
| `antlua_run_lua`          | Execute a fuel-metered Lua 5.4 script and return `emitted`, unified `diff`, and `reparse_ok`        |
| `antlua_save_tool`        | Persist a verified Lua analysis/rewrite script into `.antlua/tools/<name>.json`                     |

---

## 4. S-Expression Query Cheatsheet

```scheme
; Match rule/token by name, optional field:, nested children, @captures, and predicates
(callExpr
  callee: (ID) @fn
  args: (argList) @args
  (#eq? @fn "legacyFetch"))
```

- **Node selectors:** `(ruleName ...)`, `(TOKEN)`, `(rule#AltLabel)` or `(AltLabel)`, wildcard `_`.
- **Field constraints:** `fieldName: (Pattern)` matches ANTLR4 `fieldName=...` labels.
- **Captures:** `@name` binds the matched node into `m.name` in Lua and `captures.name` in JSON.
- **Predicates:**
  - `(#eq? @cap "literal")` / `(#not-eq? @cap "literal")`
  - `(#match? @cap "^regex$")` / `(#not-match? @cap "^regex$")`
  - `(#has-child? @cap "ruleOrToken")`
- **Comments:** `; ...` to end of line.

---

## 5. Sandboxed Lua 5.4 API Cheatsheet

Scripts run inside a pure-Rust `piccolo` Lua 5.4 VM with **no `os`, `io`, `debug`, `package`, or network access**, bounded by instruction fuel (default `2,000,000` in Studio / `20,000,000` in CLI) and `16 MiB` memory.

### Globals

| Global / Function           | Description                                                                                 |
| :-------------------------- | :------------------------------------------------------------------------------------------ |
| `grammar:describe()`        | Full `GrammarSpec` table (`name`, `kind`, `entry_rule`, `rules`, `tokens`, `compact_bnf`)   |
| `grammar:rule(name)`        | Lookup a single `RuleSpec` table by name (or `nil`)                                         |
| `tree:root()`               | Root `Node` of the CST                                                                      |
| `tree:source()`             | Full UTF-8 source string                                                                    |
| `tree:diagnostics()`        | Array of parse diagnostics (`severity`, `message`, `span`, `rule`)                          |
| `tree:query(pattern [,cb])` | Run Rust-side query; calls `cb(m)` per match or returns array of `{ root, <captures...> }`  |
| `tree:walk(visitor)`        | Depth-first walk; `visitor` is `function(node)` or `{ enter, leave, [nodeType] = fn }`      |
| `edits:replace(node, text)` | Replace `node`'s exact UTF-8 byte span                                                      |
| `edits:insert_before(n, s)` | Insert `s` immediately before `node`'s start byte                                           |
| `edits:insert_after(n, s)`  | Insert `s` immediately after `node`'s end byte                                              |
| `edits:delete(node)`        | Delete `node`'s exact UTF-8 byte span                                                       |
| `rewrite { ... }`           | High-level combinator: `{ query, where?, target?, replace }` (`replace` = string or `fn(m)`) |
| `emit(value)`               | Append any JSON-serializable Lua value to `report.emitted`                                  |
| `log(msg)`                  | Append a diagnostic line to `report.logs` (printed to `stderr` in CLI)                      |
| `re.match(pat, s)`          | Boolean Rust regex match                                                                    |
| `re.find_all(pat, s)`       | Array of all non-overlapping regex match strings                                            |
| `json.encode(v)` / `decode` | JSON encode / decode helpers                                                                |
| `tonumber(val [, base])`    | Parse string/number to Lua integer or float                                                 |

### `Node` Methods

`node:id()`, `node:type()`, `node:field_name()`, `node:text()`, `node:span()` (`{ start_byte, end_byte, start_line, start_col, end_line, end_col }`), `node:parent()`, `node:children()`, `node:child(idx)` (1-based), `node:field(name)`, `node:fields(name)`, `node:trivia()` (`{ leading, trailing }`).

---

## 6. Further Documentation

- [CLI, HTTP & MCP API Reference](./cli.md) — Every subcommand, flag, HTTP endpoint, JSON schema, and exit code.
- [Model & Algorithm Specification](./model.md) — ANTLR4 interpreter, left-recursion climbing, CST & edit invariants.
- [Formats & Lua API Specification](./format.md) — Supported `.g4` subset, query EBNF, and wire JSON schemas.
- [System Architecture](./architecture.md) — 7-crate Rust workspace, raw C-ABI WASM, and dual-mode PWA + embedded server.
- [Security & Sandboxing](./security.md) — Fuel/memory budgets, capability isolation, and local-first privacy.
