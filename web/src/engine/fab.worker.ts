// Runs the SMT2020 fab off the main thread: dataset 1, which the engine carries, loaded once as the
// worker starts. It posts every simulated week of a run as it passes.
import init, { FabDataset, runFab } from '../pkg/sim_wasm'
import type { FabReports, FabRequest, FabResponse, FabResult, FabRunRequest, FabWeek } from './fabMessages'

const post = (response: FabResponse) => self.postMessage(response)

/** Lives in WebAssembly memory for the life of the worker. */
const engine = init().then(({ memory }) => ({ memory, dataset: FabDataset.hvlm() }))
engine.then(
  ({ dataset }) =>
    post({
      type: 'ready',
      dataset: { name: dataset.name, toolGroups: dataset.toolGroups, tools: dataset.tools, products: dataset.products },
    }),
  (error: unknown) => post({ type: 'error', message: `Engine failed to load: ${String(error)}` }),
)

function run(dataset: FabDataset, request: FabRunRequest, memory: WebAssembly.Memory): FabResult {
  const { weeks, seed, strategy } = request
  const onWeek = (week: FabWeek) => post({ type: 'week', week })
  const result = runFab(dataset, weeks * 7, 0, seed, strategy, onWeek) as FabReports & {
    transitions: number
    elapsedMs: number
  }
  return { ...result, request, memoryBytes: memory.buffer.byteLength }
}

self.onmessage = async ({ data: request }: MessageEvent<FabRequest>) => {
  try {
    const { memory, dataset } = await engine
    post({ type: 'result', result: run(dataset, request.request, memory) })
  } catch (error) {
    post({ type: 'error', message: error instanceof Error ? error.message : String(error) })
  }
}
