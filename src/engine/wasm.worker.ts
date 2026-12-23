import { AntluaWasmBridge } from './wasmBridge';

let bridgePromise: Promise<AntluaWasmBridge> | null = null;

function getBridge(wasmUrl: string): Promise<AntluaWasmBridge> {
  if (!bridgePromise) {
    bridgePromise = AntluaWasmBridge.load(wasmUrl);
  }
  return bridgePromise;
}

interface WorkerRequest {
  id: number;
  wasmUrl: string;
  method: 'listBuiltins' | 'describeGrammar' | 'parse' | 'query' | 'run';
  args: unknown[];
}

self.onmessage = async (ev: MessageEvent<WorkerRequest>) => {
  const { id, wasmUrl, method, args } = ev.data;
  try {
    const bridge = await getBridge(wasmUrl);
    let result: unknown;
    switch (method) {
      case 'listBuiltins':
        result = bridge.listBuiltins();
        break;
      case 'describeGrammar':
        result = bridge.describeGrammar(args[0] as string, args[1] as string | undefined);
        break;
      case 'parse':
        result = bridge.parse(
          args[0] as string,
          args[1] as string,
          args[2] as string | undefined,
          args[3] as string | undefined,
        );
        break;
      case 'query':
        result = bridge.query(
          args[0] as string,
          args[1] as string,
          args[2] as string,
          args[3] as string | undefined,
        );
        break;
      case 'run':
        result = bridge.run(args[0] as Parameters<AntluaWasmBridge['run']>[0]);
        break;
    }
    self.postMessage({ id, ok: true, result });
  } catch (err) {
    self.postMessage({
      id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
