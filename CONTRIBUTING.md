# Contributing to AntLua

Thank you for contributing to AntLua! This repository combines a 7-crate Rust workspace (`crates/`), a raw C-ABI WebAssembly build (`public/antlua.wasm`), and a React 19 + Vite 6 + TypeScript web studio (`src/`).

## Prerequisites

- **Rust** (stable) with `rustfmt`, `clippy`, and the `wasm32-unknown-unknown` target:
  ```bash
  rustup target add wasm32-unknown-unknown
  rustup component add rustfmt clippy
  ```
- **Node.js `>= 22.0.0`** and `npm`

## Local Development

```bash
npm install
npm run build:wasm
npm run dev
```

For local native server mode:

```bash
npm run build:server
ANTLUA_DIST_DIR=./dist-server cargo run -p antlua-cli -- serve --port 7895
```

## Quality Gate

Before opening a pull request, run the unified fail-at-end check script:

```bash
npm run check
# or
./validate.sh
```

To auto-format Rust code and apply safe Clippy fixes:

```bash
./fixup.sh
```

## Documentation Standards

Whenever you add or modify CLI subcommands, HTTP endpoints, MCP tools, Lua prelude functions, query predicates, or `.g4` grammar features, update the corresponding files under `docs/`:

- `docs/onboarding.md` — Agent & human quickstart
- `docs/cli.md` — CLI, HTTP & MCP API reference
- `docs/model.md` — Domain model & algorithms
- `docs/format.md` — DSLs, Lua API & JSON schemas
- `docs/architecture.md` — Crate & build architecture
- `docs/security.md` — Sandboxing & privacy model

Static HTML and raw `.md` doc pages are compiled automatically during `npm run build` and `npm run build:server`.
