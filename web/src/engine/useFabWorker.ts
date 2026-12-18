import { useCallback, useEffect, useRef, useState } from 'react'
import type { FabDatasetInfo, FabRequest, FabResponse, FabResult, FabRunRequest, FabWeek } from './fabMessages'

interface FabState {
  /** The dataset the worker runs, once the engine is ready. */
  dataset?: FabDatasetInfo
  /** The run in progress. */
  running?: FabRunRequest
  /** The weeks of the latest run, growing while it runs. */
  weeks: FabWeek[]
  /** The result of the latest run. */
  result?: FabResult
  error?: string
}

/**
 * Owns the fab worker for the lifetime of the component and relays its weeks and results. A run
 * holds its worker until it ends, so a new run while one is in progress replaces the worker: the
 * old one is terminated with everything it holds.
 */
export function useFabWorker() {
  const workerRef = useRef<Worker | null>(null)
  const busyRef = useRef(false)
  const [state, setState] = useState<FabState>({ weeks: [] })

  const start = useCallback(() => {
    const worker = new Worker(new URL('./fab.worker.ts', import.meta.url), { type: 'module' })
    worker.onmessage = ({ data }: MessageEvent<FabResponse>) => {
      switch (data.type) {
        case 'ready':
          setState((s) => ({ ...s, dataset: data.dataset }))
          break
        case 'week': {
          const { week } = data
          setState((s) => ({ ...s, weeks: [...s.weeks, week] }))
          break
        }
        case 'result': {
          const { result } = data
          busyRef.current = false
          setState((s) => ({ ...s, running: undefined, result }))
          break
        }
        case 'error':
          busyRef.current = false
          setState((s) => ({ ...s, running: undefined, error: data.message }))
          break
      }
    }
    workerRef.current = worker
  }, [])

  const stop = useCallback(() => {
    const worker = workerRef.current
    if (!worker) return
    // Messages it posted before it stopped are not delivered.
    worker.onmessage = null
    worker.terminate()
    workerRef.current = null
    busyRef.current = false
  }, [])

  useEffect(() => {
    start()
    return stop
  }, [start, stop])

  const run = useCallback(
    (request: FabRunRequest) => {
      if (busyRef.current) {
        stop()
        start()
      }
      busyRef.current = true
      setState((s) => ({ ...s, running: request, weeks: [], result: undefined, error: undefined }))
      workerRef.current?.postMessage({ type: 'run', request } satisfies FabRequest)
    },
    [start, stop],
  )

  return { ...state, run }
}
