// Runs the SMT2020 fab off the main thread. It holds one dataset, read from the files of an
// AutoSched model folder, and posts every simulated week of a run as it passes.
import init, { FabDataset, runFab } from '../pkg/sim_wasm'
import type {
  FabDatasetInfo,
  FabReports,
  FabRequest,
  FabResponse,
  FabResult,
  FabRunRequest,
  FabWeek,
} from './fabMessages'

// Dedicated workers have FileReaderSync; the DOM library this project compiles against does not declare it.
declare const FileReaderSync: new () => { readAsArrayBuffer(blob: Blob): ArrayBuffer }

const post = (response: FabResponse) => self.postMessage(response)

const engine = init()
engine.then(
  () => post({ type: 'ready' }),
  (error: unknown) => post({ type: 'error', message: `Engine failed to load: ${String(error)}` }),
)

/** Lives in WebAssembly memory: freed when another dataset replaces it. */
let dataset: FabDataset | undefined

/** Loads a dataset, reading only the files the model uses, and keeps the previous one if it fails. */
function load(name: string, files: File[]): FabDatasetInfo {
  const byName = new Map(files.map((file) => [file.name, file]))
  const reader = new FileReaderSync()
  const loaded = FabDataset.load(name, (file: string) => {
    const found = byName.get(file)
    return found && new Uint8Array(reader.readAsArrayBuffer(found))
  })
  dataset?.free()
  dataset = loaded
  return { name: loaded.name, toolGroups: loaded.toolGroups, tools: loaded.tools, products: loaded.products }
}

function run(request: FabRunRequest, memory: WebAssembly.Memory): FabResult {
  if (!dataset) throw new Error('Choose a dataset first.')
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
    const { memory } = await engine
    switch (request.type) {
      case 'load':
        post({ type: 'loaded', dataset: load(request.name, request.files) })
        break
      case 'run':
        post({ type: 'result', result: run(request.request, memory) })
        break
    }
  } catch (error) {
    post({ type: 'error', message: error instanceof Error ? error.message : String(error) })
  }
}
