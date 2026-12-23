import { LocalRustClient } from './localClient';
import type { EngineClient } from './types';
import { WasmWorkerClient } from './wasmClient';

declare global {
  interface ImportMetaEnv {
    readonly VITE_ANTLUA_MODE?: string;
  }
}

export async function createEngineClient(): Promise<EngineClient> {
  if (import.meta.env.VITE_ANTLUA_MODE === 'server') {
    return new LocalRustClient('', 'server');
  }

  const params = new URLSearchParams(window.location.search);
  const isLocalHost =
    window.location.hostname === 'localhost' ||
    window.location.hostname === '127.0.0.1' ||
    window.location.hostname === '[::1]';

  if (isLocalHost || params.get('backend') === 'local') {
    const localUrl = 'http://127.0.0.1:7895';
    if (await LocalRustClient.probe(localUrl, 900)) {
      return new LocalRustClient(localUrl, 'paired-local');
    }
  }

  return new WasmWorkerClient('./antlua.wasm');
}
