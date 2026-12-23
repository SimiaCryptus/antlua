# AntLua (`antlua`)

**Input → ANTLR4 (`.g4`) → Parse Tree (CST) → Sandboxed Lua 5.4 → Structured Output & Validated Source Edits**

AntLua turns formal ANTLR4 grammars into a universal, executable structural interface for coding agents and developers—compiled from one Rust workspace into a zero-glue WebAssembly PWA (`https://antlua.cognotik.com`) and a single-binary native CLI (`antlua`) with an embedded web studio and stdio MCP server.

## Quick Start

### Web Studio (Offline WASM PWA)

```bash
npm install
npm run build:wasm
npm run dev
```

### Native CLI & Local Studio

```bash
npm run build:server
ANTLUA_DIST_DIR=./dist-server cargo build --release -p antlua-cli
./target/release/antlua describe -g minijs
./target/release/antlua serve --port 7895
```

### Coding Agent MCP Server

```bash
antlua mcp --workspace .
```

## Architecture

See [plan.md](./plan.md) for the full 7-crate workspace architecture, raw C-ABI WASM bridge, and sandboxed `piccolo` Lua 5.4 execution model.

## License

Dual-licensed under `MIT OR Apache-2.0`.
