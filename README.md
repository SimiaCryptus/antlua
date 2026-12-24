# AntLua (`antlua`)

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE)
[![Live Studio](https://img.shields.io/badge/studio-antlua.cognotik.com-6366f1.svg)](https://antlua.cognotik.com/)

**Input → ANTLR4 (`.g4`) → Lossless Parse Tree (CST) → Sandboxed Lua 5.4 → Structured Output & Validated Source Edits**

AntLua turns formal ANTLR4 grammars into a universal, executable structural analysis and source-rewriting engine—compiled from one 7-crate Rust workspace into a zero-glue WebAssembly PWA (`https://antlua.cognotik.com/`) and a single-binary native CLI (`antlua`) with an embedded local web studio and stdio MCP server for coding agents.

> **Documentation:** [End-User Guide](./COGNOTIK.md) · [Agent Onboarding](./docs/onboarding.md) · [CLI, HTTP & MCP API](./docs/cli.md) · [Domain Model & Algorithms](./docs/model.md) · [Formats & Lua API](./docs/format.md) · [Architecture](./docs/architecture.md) · [Security & Sandboxing](./docs/security.md) · [Contributing](./CONTRIBUTING.md)

---

## Quick Start

### Install Native CLI

```bash
curl -fsSL https://antlua.cognotik.com/install.sh | sh
antlua --version
antlua prompt
```

### CLI & MCP Usage

```bash
# Inspect a grammar (built-in or .g4 path)
antlua describe -g minijs

# Parse input into a lossless CST
antlua parse -g minijs sample.js --format tree --strict

# Fast Rust-side S-expression structural query
antlua query -g minijs -q '(callExpr callee: (ID) @fn (#eq? @fn "legacyFetch"))' sample.js --json

# Run sandboxed Lua 5.4 analysis & validated source rewrite
antlua run -g minijs -s migrate.lua sample.js --diff

# Launch local studio server with embedded UI
antlua serve --port 7895

# Start stdio MCP server for coding agents
antlua mcp --workspace .
```

### Local Development & Verification

```bash
npm install
npm run build:wasm
npm run dev                  # Start Web Studio on http://127.0.0.1:5185

# Run full Rust + WASM + TypeScript + CLI quality gate
npm run check
```

---

## Architecture

AntLua is a 7-crate Rust workspace (`antlua-core`, `antlua-antlr`, `antlua-query`, `antlua-edit`, `antlua-lua`, `antlua-wasm`, `antlua-cli`) paired with a React 19 + Vite 6 + Monaco Editor studio. See [docs/architecture.md](./docs/architecture.md) for the crate topology, raw C-ABI WASM bridge, and dual-mode PWA + embedded server build.

---

## License

Dual-licensed under `MIT OR Apache-2.0`. See [LICENSE](./LICENSE).
