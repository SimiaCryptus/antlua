# AntLua — Data & File Format Specification

This document specifies all text DSLs, file formats, Lua prelude bindings, and JSON wire schemas consumed or emitted by AntLua.

---

## 1. ANTLR4 Grammar Format (`.g4`)

- **Extension:** `.g4` (combined `grammar Name;`, parser-only `parser grammar Name;`, or lexer-only `lexer grammar Name;`)
- **MIME Type:** `text/plain; charset=utf-8`
- **Encoding:** UTF-8

### Supported ANTLR4 Subset

| Construct                  | Syntax Example                                      | Status / Notes                                             |
| :------------------------- | :-------------------------------------------------- | :--------------------------------------------------------- |
| Combined / Split grammars  | `grammar MiniJS;`, `parser grammar P;`, `lexer grammar L;` | Supported (`--lexer` / `lexer_grammar` merges split files) |
| Parser rules & alternatives| `stmt : fnDecl \| varDecl ;`                        | Supported                                                  |
| Labeled alternatives       | `expr : expr '*' expr # MulDiv`                     | Supported (`alt_label` exposed in CST & queries)           |
| Element & list labels      | `callee=ID`, `items+=expr`                          | Supported (`field_name` exposed in CST, queries, & Lua)    |
| Quantifiers                | `?`, `*`, `+`, `*?`, `+?`                           | Supported (greedy and non-greedy)                          |
| Direct left recursion      | `expr : expr '+' expr \| INT ;`                     | Supported via precedence climbing (`<assoc=right>` aware)  |
| Lexer rules & fragments    | `ID: [a-zA-Z_][a-zA-Z0-9_]*;`, `fragment DIGIT: ...`| Supported                                                  |
| Character classes & negated| `[0-9]+`, `~[\r\n]*`, `.`                           | Supported                                                  |
| Lexer commands             | `-> skip`, `-> channel(HIDDEN)`, `-> pushMode(M)`   | Supported (`popMode`, `mode(M)`, custom channels)          |
| Host actions / predicates  | `@members { ... }`, `{ code }`, `{ pred }?`         | Stripped safely with structured `PortabilityWarning`       |

---

## 2. S-Expression Structural Query DSL

### EBNF Grammar

```ebnf
query       ::= ws pattern ws EOF ;
pattern     ::= wildcard capture?
              | '(' ws type_name (ws item)* ws ')' capture? ;
item        ::= predicate
              | field_name ws ':' ws pattern
              | pattern ;
predicate   ::= '(' ws pred_name ws '@' ident ws string_lit ws ')' ;
pred_name   ::= '#eq?' | '#not-eq?' | '#match?' | '#not-match?' | '#has-child?' ;
capture     ::= '@' ident ;
wildcard    ::= '_' ;
type_name   ::= ident ;                 (* ruleName, TOKEN, AltLabel, ruleName#AltLabel, or _ *)
field_name  ::= ident ;
ident       ::= [A-Za-z0-9_#-?]+ ;
string_lit  ::= '"' ( '\\' [nrt\\"] | [^"\\] )* '"' ;
comment     ::= ';' [^\n]* '\n'? ;
```

### Annotated Examples

```scheme
; Minimal: find all identifiers
(ID) @ident

; Full-featured: find calls to legacyFetch or oldFetch whose argument list has a string literal
(callExpr
  callee: (ID) @fn
  args: (argList) @args
  (#match? @fn "^(legacy|old)Fetch$")
  (#has-child? @args "stringLit"))
```

---

## 3. Sandboxed Lua 5.4 Script Format (`.lua`)

- **Extension:** `.lua`
- **Dialect:** Lua 5.4 (`piccolo` pure-Rust VM, `Lua::core()` stdlib + `tonumber` polyfill)
- **Forbidden / Absent:** `os`, `io`, `debug`, `package`, `require`, `dofile`, `loadfile` are not exposed.

### Prelude Globals & `Node` Interface

```lua
-- Grammar reflection
local spec = grammar:describe()      -- GrammarSpec table
local rule = grammar:rule("expr")    -- RuleSpec table or nil

-- Tree inspection & traversal
local root = tree:root()             -- Node
local src  = tree:source()           -- string
local diag = tree:diagnostics()      -- ParseDiagnostic[]
local hits = tree:query(pattern)     -- { { root = Node, <cap> = Node }, ... }
tree:query(pattern, function(m) ... end)
tree:walk(function(node) ... end)
tree:walk({ enter = fn, leave = fn, callExpr = fn })

-- Node methods
node:id()           -- integer NodeId
node:type()         -- string (alt_label or rule_name or token_name)
node:field_name()   -- string or nil
node:text()         -- string (exact source slice)
node:span()         -- { start_byte, end_byte, start_line, start_col, end_line, end_col }
node:parent()       -- Node or nil
node:children()     -- Node[]
node:child(i)       -- Node or nil (1-based)
node:field(name)    -- first child Node with field_name == name, or nil
node:fields(name)   -- Node[] of all children with field_name == name
node:trivia()       -- { leading = Token[], trailing = Token[] }

-- Edits & rewrite combinator
edits:replace(node, text)
edits:insert_before(node, text)
edits:insert_after(node, text)
edits:delete(node)
rewrite {
  query   = "(...)",
  where   = function(m) return true end,       -- optional
  target  = "capName",                         -- optional (defaults to m.root)
  replace = function(m) return "..." end,      -- string or function(m) -> string
}

-- Output, regex & JSON helpers
emit(value)                 -- JSON-serializable Lua value -> report.emitted
log(message)                -- string -> report.logs (stderr in CLI)
re.match(pattern, str)      -- boolean
re.find_all(pattern, str)   -- string[]
json.encode(val)            -- JSON string
json.decode(str)            -- Lua value
```

---

## 4. JSON Wire & Storage Schemas

### `Span`

```json
{
  "start_byte": 62,
  "end_byte": 98,
  "start_line": 3,
  "start_col": 15,
  "end_line": 3,
  "end_col": 51
}
```

### `EditOp` (Internally Tagged by `"op"`)

```json
{ "op": "replace", "start_byte": 62, "end_byte": 98, "text": "fetchV2(userId, \"users\")" }
{ "op": "insert_before", "byte_offset": 62, "text": "/* note */ " }
{ "op": "insert_after", "byte_offset": 98, "text": " /* end */" }
{ "op": "delete", "start_byte": 62, "end_byte": 98 }
```

### `RunReport`

```json
{
  "grammar_name": "MiniJS",
  "start_rule": "program",
  "emitted": [{ "fn": "legacyFetch", "line": 3 }],
  "logs": [],
  "edits": [{ "op": "replace", "start_byte": 62, "end_byte": 98, "text": "..." }],
  "edit_result": {
    "patched": "...",
    "diff": "--- a/sample.js\n+++ b/sample.js\n...",
    "applied_count": 2,
    "changed": true,
    "reparse_ok": true,
    "reparse_diagnostics": []
  },
  "parse_diagnostics": [],
  "portability_warnings": [],
  "telemetry": {
    "parse_ms": 0.42,
    "lua_ms": 1.15,
    "fuel_used": 14820,
    "fuel_limit": 2000000,
    "nodes_visited": 124,
    "matches_found": 2,
    "edits_applied": 2
  }
}
```

### Saved Agent Tool (`.antlua/tools/<name>.json`)

Created by `antlua_save_tool` (MCP) or `POST /api/v1/tools` (HTTP):

```json
{
  "name": "migrate-legacy-fetch",
  "grammar": "minijs",
  "lua": "rewrite { query = \"(callExpr callee: (ID) @fn)\", replace = \"...\" }",
  "description": "Rewrite legacyFetch calls to fetchV2 with retry options."
}
```

---

## 5. Versioning, Security & Limits

- **Forward Compatibility:** JSON parsers ignore unknown optional fields; `RunReport` omits optional null/empty fields (`error`, `edit_result`, `reparse_diagnostics`) via `skip_serializing_if`.
- **Execution Caps (Defaults):**
  - `max_fuel`: `2,000,000` (WASM Studio default) / `20,000,000` (CLI & MCP default)
  - `max_memory_bytes`: `16,777,216` (`16 MiB`)
  - `max_emits`: `10,000`
  - `max_edits`: `5,000`
  - `repo/run` file limit: `500` files per workspace scan (skipping `.git`, `node_modules`, `target`, `dist`, `dist-server`).
