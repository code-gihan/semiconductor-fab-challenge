// A value with its history, to undo changes and redo them. The history keeps the last LIMIT values.
import { type SetStateAction, useCallback, useState } from 'react'

const LIMIT = 100

interface History<T> {
  past: T[]
  present: T
  future: T[]
}

export function useHistory<T>(first: T) {
  const [history, setHistory] = useState<History<T>>({ past: [], present: first, future: [] })

  /** Changes the value; what was undone can no longer be redone. */
  const set = useCallback((change: SetStateAction<T>) => {
    setHistory((history) => {
      const { past, present } = history
      const next = change instanceof Function ? change(present) : change
      return next === present ? history : { past: [...past, present].slice(-LIMIT), present: next, future: [] }
    })
  }, [])

  const undo = useCallback(() => {
    setHistory((history) => {
      const { past, present, future } = history
      return past.length === 0 ? history : { past: past.slice(0, -1), present: past[past.length - 1], future: [present, ...future] }
    })
  }, [])

  const redo = useCallback(() => {
    setHistory((history) => {
      const { past, present, future } = history
      return future.length === 0 ? history : { past: [...past, present], present: future[0], future: future.slice(1) }
    })
  }, [])

  return { value: history.present, set, undo, redo, canUndo: history.past.length > 0, canRedo: history.future.length > 0 }
}
