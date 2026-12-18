import { useCallback, useEffect, useRef, useState } from 'react'
import type { HoldModelRequest, RunResult, WorkerResponse } from './messages'

interface WorkerState {
  /** Set once the engine has loaded. */
  engineVersion?: string
  running: boolean
  /** The latest result. */
  result?: RunResult
  /** The latest result of each event list, all run with the settings of the latest run. */
  comparison: RunResult[]
  error?: string
}

const sameSettings = (a: HoldModelRequest, b: HoldModelRequest) =>
  a.hold === b.hold && a.endSeconds === b.endSeconds && a.seed === b.seed

/** Adds a result to the comparison, dropping results that were run with other settings. */
const compareWith = (comparison: RunResult[], result: RunResult) => [
  ...comparison.filter(
    (r) =>
      sameSettings(r.request, result.request) && r.request.eventList !== result.request.eventList,
  ),
  result,
]

/** Owns the simulation worker for the lifetime of the component and relays its results. */
export function useSimulationWorker() {
  const workerRef = useRef<Worker | null>(null)
  const [state, setState] = useState<WorkerState>({ running: false, comparison: [] })

  useEffect(() => {
    const worker = new Worker(new URL('./simulation.worker.ts', import.meta.url), {
      type: 'module',
    })
    worker.onmessage = ({ data }: MessageEvent<WorkerResponse>) => {
      switch (data.type) {
        case 'ready':
          setState((s) => ({ ...s, engineVersion: data.engineVersion }))
          break
        case 'result': {
          const { request, executedEvents, endTime, elapsedMs } = data
          const result = { request, executedEvents, endTime, elapsedMs }
          setState((s) => ({
            ...s,
            running: false,
            result,
            comparison: compareWith(s.comparison, result),
          }))
          break
        }
        case 'error':
          setState((s) => ({ ...s, running: false, error: data.message }))
          break
      }
    }
    workerRef.current = worker
    return () => {
      worker.terminate()
      workerRef.current = null
    }
  }, [])

  const run = useCallback((request: HoldModelRequest) => {
    setState((s) => ({ ...s, running: true, error: undefined }))
    workerRef.current?.postMessage(request)
  }, [])

  return { ...state, run }
}
