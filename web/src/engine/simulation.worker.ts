// Runs the WebAssembly engine off the main thread, so a long simulation never freezes the page.
import init, { EventListKind, engineVersion, runHoldModel } from '../pkg/sim_wasm'
import type { HoldModelRequest, WorkerResponse } from './messages'

const post = (response: WorkerResponse) => self.postMessage(response)

const engineReady = init().then(
  () => post({ type: 'ready', engineVersion: engineVersion() }),
  (error: unknown) => post({ type: 'error', message: `Engine failed to load: ${String(error)}` }),
)

self.onmessage = async ({ data: request }: MessageEvent<HoldModelRequest>) => {
  await engineReady
  try {
    const { eventList, hold, endSeconds, seed } = request
    const summary = runHoldModel(EventListKind[eventList], hold, endSeconds, seed)
    const { executedEvents, endTime, elapsedMs } = summary
    // The summary lives in WebAssembly memory until freed.
    summary.free()
    post({ type: 'result', request, executedEvents, endTime, elapsedMs })
  } catch (error) {
    post({ type: 'error', message: String(error) })
  }
}
