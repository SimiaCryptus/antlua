#!/usr/bin/env node
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const outPath = resolve(root, 'public', 'antlua.wasm');
const rawWasm = resolve(root, 'target', 'wasm32-unknown-unknown', 'wasm-release', 'antlua_wasm.wasm');

execFileSync(
  'cargo',
  ['build', '--profile', 'wasm-release', '--target', 'wasm32-unknown-unknown', '-p', 'antlua-wasm'],
  { cwd: root, stdio: 'inherit' },
);

mkdirSync(dirname(outPath), { recursive: true });
copyFileSync(rawWasm, outPath);

// Optional wasm-opt size pass if installed.
try {
  execFileSync('wasm-opt', ['-Oz', '--enable-bulk-memory', outPath, '-o', outPath], {
    stdio: 'inherit',
  });
} catch {
  // wasm-opt not installed; continue with cargo wasm-release output.
}

// Verify zero unexpected host imports.
const bytes = readFileSync(outPath);
const mod = new WebAssembly.Module(bytes);
const imports = WebAssembly.Module.imports(mod);
if (imports.length > 0) {
  console.error('ERROR: antlua.wasm has unexpected host imports:', imports);
  process.exit(1);
}

const kb = (statSync(outPath).size / 1024).toFixed(1);
console.log(`Built ${outPath} (${kb} KiB, 0 host imports)`);
