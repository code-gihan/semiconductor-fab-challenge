import { useCallback, useEffect, useRef, useState } from 'react'
import type { FabDatasetInfo, FabRequest, FabResponse, FabResult, FabRunRequest, FabWeek } from './fabMessages'

interface FabState {
  ready: boolean
  /** The dataset the worker holds. */
  dataset?: FabDatasetInfo
  loading: boolean
  /** The run in progress. */
  running?: FabRunRequest
  /** The weeks of the latest run, growing while it runs. */
  weeks: FabWeek[]
  /** The result of the latest run. */
  result?: FabResult
  error?: string
}

const OPTIONS_FILE = 'options.def'

/** The folder part of a file's path within the folder the visitor chose, such as `HVLM_Model.asd/`. */
const folderOf = (file: File) => file.webkitRelativePath.slice(0, -file.name.length)

/**
 * The AutoSched model among the files of a chosen folder: the files of the one folder that holds
 * `options.def`, named after that folder.
 */
export function autoSchedModel(files: File[]): { name: string; files: File[] } {
  const folders = new Set(files.filter((file) => file.name === OPTIONS_FILE).map(folderOf))
  if (folders.size !== 1) {
    throw new Error(
      folders.size === 0
        ? `This folder holds no AutoSched model: choose the folder with ${OPTIONS_FILE} in it.`
        : `This folder holds ${folders.size} AutoSched models: choose one of them.`,
    )
  }
  const [folder] = folders
  const name = folder.split('/').at(-2)?.replace(/\.asd$/, '') || 'AutoSched model'
  return { name, files: files.filter((file) => folderOf(file) === folder) }
}

/** Owns the fab worker for the lifetime of the component and relays its weeks and results. */
export function useFabWorker() {
  const workerRef = useRef<Worker | null>(null)
  const [state, setState] = useState<FabState>({ ready: false, loading: false, weeks: [] })

  useEffect(() => {
    const worker = new Worker(new URL('./fab.worker.ts', import.meta.url), { type: 'module' })
    worker.onmessage = ({ data }: MessageEvent<FabResponse>) => {
      switch (data.type) {
        case 'ready':
          setState((s) => ({ ...s, ready: true }))
          break
        case 'loaded':
          // Results of another dataset no longer apply.
          setState((s) => ({ ...s, loading: false, dataset: data.dataset, weeks: [], result: undefined }))
          break
        case 'week': {
          const { week } = data
          setState((s) => ({ ...s, weeks: [...s.weeks, week] }))
          break
        }
        case 'result': {
          const { result } = data
          setState((s) => ({ ...s, running: undefined, result }))
          break
        }
        case 'error':
          setState((s) => ({ ...s, loading: false, running: undefined, error: data.message }))
          break
      }
    }
    workerRef.current = worker
    return () => {
      worker.terminate()
      workerRef.current = null
    }
  }, [])

  const load = useCallback((chosen: File[]) => {
    try {
      const { name, files } = autoSchedModel(chosen)
      setState((s) => ({ ...s, loading: true, error: undefined }))
      workerRef.current?.postMessage({ type: 'load', name, files } satisfies FabRequest)
    } catch (error) {
      setState((s) => ({ ...s, error: (error as Error).message }))
    }
  }, [])

  const run = useCallback((request: FabRunRequest) => {
    setState((s) => ({ ...s, running: request, weeks: [], result: undefined, error: undefined }))
    workerRef.current?.postMessage({ type: 'run', request } satisfies FabRequest)
  }, [])

  return { ...state, load, run }
}
