// Messages between the UI and the simulation worker.

export const EVENT_LISTS = ['EventList', 'MListEventList', 'MultiTierMListEventList'] as const

export type EventListName = (typeof EVENT_LISTS)[number]

/** Runs the engine's hold model (see `runHoldModel` in crates/sim-wasm). */
export interface HoldModelRequest {
  eventList: EventListName
  hold: number
  endSeconds: number
  seed: number
}

export interface RunResult {
  /** The request this result answers. */
  request: HoldModelRequest
  executedEvents: number
  /** Simulated seconds at the last executed event. */
  endTime: number
  /** Wall-clock milliseconds the run took. */
  elapsedMs: number
}

export type WorkerResponse =
  | { type: 'ready'; engineVersion: string }
  | ({ type: 'result' } & RunResult)
  | { type: 'error'; message: string }
