# AntLua — CLI, HTTP & MCP API Reference

`antlua` is a single-binary native Rust CLI that embeds the full ANTLR4 interpreter, S-expression query engine, sandboxed Lua 5.4 VM, validated byte-span editor, local HTTP studio (`antlua serve`), and stdio Model Context Protocol server (`antlua mcp`).

---

## Synopsis

```text
antlua <COMMAND> [OPTIONS] [ARGS]
```

### Global Flags & Environment Variables

| Flag / Env Var | Default | Description                                                                                 |
| :------------- | :------ | :------------------------------------------------------------------------------------------ |
| `-h, --help`   | —       | Print help for `antlua` or a subcommand and exit `0`                                        |
| `-V, --version`| —       | Print the binary version (`antlua 0.1.0`) and exit `0`                                      |
| `RUST_LOG`     | `warn`  | `tracing_subscriber` filter written strictly to `stderr` (e.g. `RUST_LOG=info` or `debug`)  |

### Stream & Exit Code Contract

- **`stdout`**: Reserved exclusively for structured command output (compact BNF, parse trees, JSON, diffs, NDJSON emitted records, or JSON-RPC frames in `mcp` mode).
- **`stderr`**: All diagnostic logs (`RUST_LOG`), Lua `log(...)` lines (`[lua] ...`), and error messages (`antlua error: ...`).
- **Standard input (`-`)**: Subcommands accepting `[INPUT]` read from `stdin` when the path is omitted or `-`.

| Exit Code | Meaning                                                                                        |
| :-------: | :--------------------------------------------------------------------------------------------- |
|    `0`    | Success (valid parse, script succeeded, `--check` found no pending edits)                      |
|    `1`    | Domain failure (`parse --strict` syntax errors, Lua runtime/budget error, re-parse validation failure, or `run --check` detected pending edits) |
|    `2`    | Usage / CLI argument / file I/O / grammar compilation / query syntax error                     |

---

## Subcommands

### `antlua describe`

Inspect an ANTLR4 `.g4` grammar (or built-in grammar name) and output compact BNF or structured `GrammarSpec` JSON.

```text
antlua describe -g, --grammar <GRAMMAR> [--lexer <PATH>] [--format <bnf|json>] [--json]
```

| Flag                | Type     | Default | Description                                                                    |
| :------------------ | :------- | :------ | :----------------------------------------------------------------------------- |
| `-g, --grammar`     | `string` | _req_   | Path to a `.g4` file or built-in name (`minijs`, `expr`, `json`, `sql`, `graphql`) |
| `--lexer`           | `path`   | —       | Optional separate lexer `.g4` file for split grammars                          |
| `--format`          | `string` | `bnf`   | Output format: `bnf` or `json`                                                 |
| `--json`            | `bool`   | `false` | Shorthand for `--format json`                                                  |

```bash
antlua describe -g minijs
antlua describe -g path/to/Parser.g4 --lexer path/to/Lexer.g4 --json
```

---

### `antlua parse`

Parse an input file (or `stdin`) into a lossless Concrete Syntax Tree (CST).

```text
antlua parse -g, --grammar <GRAMMAR> [--lexer <PATH>] [-r, --rule <RULE>] [--format <tree|sexpr|json>] [--strict] [INPUT]
```

| Flag            | Type     | Default | Description                                                    |
| :-------------- | :------- | :------ | :------------------------------------------------------------- |
| `-g, --grammar` | `string` | _req_   | `.g4` path or built-in grammar name                            |
| `--lexer`       | `path`   | —       | Optional separate lexer `.g4` file                             |
| `-r, --rule`    | `string` | _entry_ | Override start rule (defaults to grammar's first parser rule)  |
| `--format`      | `string` | `tree`  | Output format: `tree` (indented), `sexpr`, or `json`           |
| `--strict`      | `bool`   | `false` | Exit with code `1` if any `error`-severity parse diagnostic exists |
| `INPUT`         | `path`   | `stdin` | Input file path (omit or `-` to read `stdin`)                  |

```bash
echo 'x = 1 + 2 * 3;' | antlua parse -g expr --format sexpr --strict
```

---

### `antlua query`

Run a Rust-side S-expression structural query over an input file (or `stdin`).

```text
antlua query -g, --grammar <GRAMMAR> -q, --query <PATTERN> [-r, --rule <RULE>] [--json] [INPUT]
```

| Flag            | Type     | Default | Description                                                    |
| :-------------- | :------- | :------ | :------------------------------------------------------------- |
| `-g, --grammar` | `string` | _req_   | `.g4` path or built-in grammar name                            |
| `-q, --query`   | `string` | _req_   | S-expression structural query pattern                          |
| `-r, --rule`    | `string` | _entry_ | Override start rule                                            |
| `--json`        | `bool`   | `false` | Emit JSON array of `QueryMatch` objects (`root`, `captures`)   |
| `INPUT`         | `path`   | `stdin` | Input file path (omit or `-` to read `stdin`)                  |

```bash
antlua query -g minijs -q '(callExpr callee: (ID) @fn)' app.js --json
```

---

### `antlua run`

Execute a sandboxed Lua 5.4 script over an input file (or `stdin`) for analysis, extraction, and validated source rewriting.

```text
antlua run -g, --grammar <GRAMMAR> (--script <FILE> | -e, --eval <LUA>) [OPTIONS] [INPUT]
```

| Flag                 | Type     | Default      | Description                                                                             |
| :------------------- | :------- | :----------- | :-------------------------------------------------------------------------------------- |
| `-g, --grammar`      | `string` | _req_        | `.g4` path or built-in grammar name                                                     |
| `--lexer`            | `path`   | —            | Optional separate lexer `.g4` file                                                      |
| `-s, --script`       | `path`   | —            | Path to a `.lua` script file (required unless `--eval` is given)                        |
| `-e, --eval`         | `string` | —            | Inline Lua 5.4 source code                                                              |
| `-r, --rule`         | `string` | _entry_      | Override start rule                                                                     |
| `--in-place`         | `bool`   | `false`      | Write patched source back to `INPUT` when edits succeed and pass re-parse validation    |
| `--diff`             | `bool`   | `false`      | Print unified diff of edits to `stdout` instead of emitted NDJSON records               |
| `--check`            | `bool`   | `false`      | Exit `1` if edits would modify the file (CI lint/format gate)                           |
| `--validate-reparse` | `bool`   | `true`       | Re-parse patched output against the grammar; fail with exit `1` on syntax errors        |
| `--max-fuel`         | `u64`    | `20000000`   | Maximum Lua instruction fuel budget                                                     |
| `--json`             | `bool`   | `false`      | Emit full `RunReport` JSON object to `stdout`                                           |
| `INPUT`              | `path`   | `stdin`      | Input file path (omit or `-` to read `stdin`)                                           |

Default output mode (neither `--json` nor `--diff`) prints one JSON line (NDJSON) per `emit(...)` call to `stdout` and prints `log(...)` messages to `stderr` prefixed with `[lua] `.

```bash
antlua run -g sql -e '
tree:query("(selectStmt table: (ID) @tbl)", function(m)
  emit({ table = m.tbl:text(), line = m.tbl:span().start_line })
end)
' query.sql
```

---

### `antlua builtins`

List the built-in starter grammars and recipes (`minijs`, `expr`, `json`, `sql`, `graphql`).

```text
antlua builtins [--json]
```

---

### `antlua prompt`

Print a compact, LLM-ready onboarding & API cheatsheet (CLI commands, S-expression query syntax, Lua 5.4 prelude API, and MCP tools) to `stdout`.

```text
antlua prompt
```

---

### `antlua serve`

Launch the local Axum HTTP studio server with the embedded web UI and native workspace endpoints.

```text
antlua serve [--host <ADDR>] [--port <PORT>] [--workspace <DIR>]
```

| Flag          | Type     | Default     | Description                                                        |
| :------------ | :------- | :---------- | :----------------------------------------------------------------- |
| `--host`      | `string` | `127.0.0.1` | Bind address (loopback by default)                                 |
| `--port`      | `u16`    | `7895`      | TCP port (the hosted PWA auto-pairs with `127.0.0.1:7895` locally) |
| `--workspace` | `path`   | `.`         | Root workspace directory for `/api/v1/repo/run` and `.antlua/tools`|

---

### `antlua mcp`

Start a stdio JSON-RPC 2.0 Model Context Protocol (MCP) server (`protocolVersion: "2024-11-05"`).

```text
antlua mcp [--workspace <DIR>] [--max-fuel <N>]
```

| Flag          | Type   | Default    | Description                                            |
| :------------ | :----- | :--------- | :----------------------------------------------------- |
| `--workspace` | `path` | `.`        | Workspace root for relative grammar/input file lookups |
| `--max-fuel`  | `u64`  | `20000000` | Per-call Lua instruction fuel cap                      |

#### Supported JSON-RPC Methods

- `initialize` — Returns `protocolVersion`, `capabilities.tools`, and `serverInfo`.
- `tools/list` — Returns JSON Schema definitions for all 5 tools:
  1. `antlua_describe_grammar({ grammar })`
  2. `antlua_parse_sample({ grammar, input, start_rule?, max_depth? })`
  3. `antlua_query_repo({ grammar, query, input?, path? })`
  4. `antlua_run_lua({ grammar, lua, input?, path?, validate_reparse? })`
  5. `antlua_save_tool({ name, grammar, lua, description? })`
- `tools/call` — Executes the requested tool and returns pretty-printed JSON inside `content[0].text` (or `isError: true` on failure).

---

## Local Studio HTTP API (`antlua serve`)

All JSON endpoints live under `/api/v1/` and return `400 Bad Request` with `{ "error": "..." }` on malformed grammars or queries.

| Method & Path       | Request Body / Behavior                                                                                     | Response                                                              |
| :------------------ | :---------------------------------------------------------------------------------------------------------- | :-------------------------------------------------------------------- |
| `GET /api/v1/health`| Health probe (used by PWA auto-pairing)                                                                     | `{ ok, version, mode, embedded_ui, workspace, capabilities }`         |
| `GET /api/v1/builtins` | List built-in starter examples                                                                           | `BuiltinExample[]`                                                    |
| `POST /api/v1/describe` | `{ grammar, lexer_grammar? }`                                                                           | `GrammarSpec`                                                         |
| `POST /api/v1/parse` | `{ grammar, lexer_grammar?, input, start_rule? }`                                                          | `ParseTree`                                                           |
| `POST /api/v1/query` | `{ grammar, lexer_grammar?, input, query, start_rule? }`                                                   | `{ matches: QueryMatch[], diagnostics: ParseDiagnostic[] }`           |
| `POST /api/v1/run`  | `{ grammar, lexer_grammar?, input, lua, start_rule?, budget?, validate_reparse?, file_label? }`             | `RunReport`                                                           |
| `POST /api/v1/repo/run` | `{ grammar, lua, extension?, start_rule?, validate_reparse? }` (parallel Rayon scan up to 500 files)    | `{ files_scanned, results: [{ file, report }] }`                      |
| `GET /api/v1/tools` | List saved recipes in `<workspace>/.antlua/tools/*.json`                                                    | `SavedTool[]`                                                         |
| `POST /api/v1/tools`| Save `{ name, grammar, lua, description? }` into `.antlua/tools/<safe_name>.json`                           | `{ ok: true, path }`                                                  |
