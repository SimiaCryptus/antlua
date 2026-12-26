#!/usr/bin/env node
import { spawnSync } from 'node:child_process';
import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const failFast = args.includes('--fail-fast');
const isWin = process.platform === 'win32';
const npmCmd = isWin ? 'npm.cmd' : 'npm';

const steps = [
  { name: 'rust-fmt', cmd: 'cargo', argv: ['fmt', '--all', '--', '--check'] },
  {
    name: 'rust-clippy',
    cmd: 'cargo',
    argv: ['clippy', '--workspace', '--all-targets', '--', '-D', 'warnings'],
  },
  { name: 'rust-test', cmd: 'cargo', argv: ['test', '--workspace'] },
  { name: 'wasm-build', cmd: 'node', argv: ['scripts/build-wasm.mjs'] },
  { name: 'docs-render', cmd: 'node', argv: ['scripts/docs-render.mjs'] },
  { name: 'web-typecheck', cmd: npmCmd, argv: ['run', 'typecheck'] },
  { name: 'wasm-parity-test', cmd: npmCmd, argv: ['run', 'test'] },
  { name: 'web-build-pwa', cmd: npmCmd, argv: ['run', 'build'] },
  { name: 'web-build-server', cmd: npmCmd, argv: ['run', 'build:server'] },
  {
    name: 'cli-release-build',
    cmd: 'cargo',
    argv: ['build', '--release', '-p', 'antlua-cli'],
    env: { ...process.env, ANTLUA_DIST_DIR: resolve(root, 'dist-server') },
  },
  {
    name: 'cli-smoke-describe',
    cmd: resolve(root, 'target', 'release', 'antlua'),
    argv: ['describe', '-g', 'minijs', '--json'],
  },
  {
    name: 'cli-smoke-prompt',
    cmd: resolve(root, 'target', 'release', 'antlua'),
    argv: ['prompt'],
  },
  { name: 'shell-syntax', cmd: 'bash', argv: ['-n', 'validate.sh', 'fixup.sh', 'deploy.sh'] },
  { name: 'install-syntax', cmd: 'sh', argv: ['-n', 'install.sh'] },
];

const results = [];
let failed = false;

for (const step of steps) {
  const t0 = Date.now();
  console.log(`\n==> [${step.name}] ${step.cmd} ${step.argv.join(' ')}`);
  const res = spawnSync(step.cmd, step.argv, {
    cwd: root,
    stdio: 'inherit',
    env: step.env ?? process.env,
    shell: isWin && step.cmd === npmCmd,
  });
  const ok = res.status === 0;
  results.push({ name: step.name, ok, status: res.status, ms: Date.now() - t0 });
  if (!ok) {
    failed = true;
    if (failFast) break;
  }
}

mkdirSync(resolve(root, 'reports'), { recursive: true });
writeFileSync(
  resolve(root, 'reports', 'check-summary.json'),
  JSON.stringify({ ok: !failed, timestamp: new Date().toISOString(), results }, null, 2),
);

console.log('\n=== Check Summary ===');
for (const r of results) {
  console.log(`  ${r.ok ? 'PASS' : 'FAIL'}  ${r.name} (${r.ms}ms)`);
}

if (process.env.GITHUB_STEP_SUMMARY) {
  const lines = [
    '## AntLua Quality Gate Summary',
    '',
    '| Step | Status | Duration |',
    '| :--- | :---: | ---: |',
    ...results.map((r) => `| \`${r.name}\` | ${r.ok ? '✅ PASS' : '❌ FAIL'} | ${r.ms}ms |`),
    '',
  ];
  appendFileSync(process.env.GITHUB_STEP_SUMMARY, lines.join('\n'));
}

process.exit(failed ? 1 : 0);
