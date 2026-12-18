// Messages between the UI and the fab worker, which runs the SMT2020 fab model (see `runFab` in
// crates/sim-wasm).

/** The dataset the worker holds. */
export interface FabDatasetInfo {
  name: string
  toolGroups: number
  tools: number
  products: string[]
}

export interface FabRunRequest {
  weeks: number
  seed: number
  /** The lot ranking every tool group applies, or null for each tool group's own. */
  ranks: string[] | null
}

/** The fab at the end of a simulated week; all but the WIP are counted from the start. */
export interface FabWeek {
  day: number
  /** Lots in the fab. */
  wip: number
  released: number
  completed: number
  /** Critical queue time segments that lots completed, and those violated. */
  queueTimes: number
  queueTimeViolations: number
}

/** The reports of a run, as columns; only the columns the page shows are declared. */
export interface FabReports {
  fab: {
    released: Float64Array
    completed: Float64Array
    cycle_time_mean_days: Float64Array
    flow_factor_mean: Float64Array
    on_time_percent: Float64Array
    wip_mean_lots: Float64Array
  }
  queueTimes: {
    product: string[]
    segments: Float64Array
    violated_percent: Float64Array
    violation_mean_hours: Float64Array
  }
  toolGroups: {
    tool_group: string[]
    utilization_percent: Float64Array
    queue_mean_lots: Float64Array
  }
}

export interface FabResult extends FabReports {
  /** The request this result answers. */
  request: FabRunRequest
  /** DEVS transitions the run executed. */
  transitions: number
  /** Wall-clock milliseconds the run took. */
  elapsedMs: number
  /** Size of the WebAssembly memory after the run. */
  memoryBytes: number
}

export type FabRequest =
  | { type: 'load'; name: string; files: File[] }
  | { type: 'run'; request: FabRunRequest }

export type FabResponse =
  | { type: 'ready' }
  | { type: 'loaded'; dataset: FabDatasetInfo }
  | { type: 'week'; week: FabWeek }
  | { type: 'result'; result: FabResult }
  | { type: 'error'; message: string }
