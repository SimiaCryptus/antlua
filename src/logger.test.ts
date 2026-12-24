import { beforeEach, describe, expect, it } from 'vitest';
import {
  buildDiagnosticsReport,
  clearLogs,
  createLogger,
  getLogLevel,
  getRecentLogs,
  setLogLevel,
  summarizeValue,
} from './logger';

describe('structured logger', () => {
  beforeEach(() => {
    clearLogs();
    setLogLevel('debug');
  });

  it('records scoped entries and respects log level filtering', () => {
    const log = createLogger('engine');
    setLogLevel('warn');
    expect(getLogLevel()).toBe('warn');

    log.info('ignored info');
    log.warn('kept warning', { count: 2 });
    log.error('kept error');

    const entries = getRecentLogs();
    expect(entries).toHaveLength(2);
    expect(entries[0].scope).toBe('engine');
    expect(entries[0].level).toBe('warn');
    expect(entries[1].level).toBe('error');
  });

  it('redacts secrets and truncates large payloads in diagnostics', () => {
    const out = summarizeValue({
      apiKey: 'sk-secret-123',
      token: 'abc',
      safe: 'hello',
      bytes: new Uint8Array(64),
    }) as Record<string, unknown>;

    expect(out.apiKey).toBe('[REDACTED]');
    expect(out.token).toBe('[REDACTED]');
    expect(out.safe).toBe('hello');
    expect(out.bytes).toBe('Uint8Array(64)');

    const report = JSON.parse(buildDiagnosticsReport({ backend: 'wasm' })) as {
      app: string;
      backend: string;
    };
    expect(report.app).toBe('AntLua Studio');
    expect(report.backend).toBe('wasm');
  });
});
