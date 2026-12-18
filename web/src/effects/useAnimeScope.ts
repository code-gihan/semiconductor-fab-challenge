import { createScope } from 'animejs'
import { type DependencyList, useEffect, useRef } from 'react'

/** Builds the animations of one component inside its root element; may return a cleanup. */
export type AnimeSetup<T extends HTMLElement> = (context: {
  root: T
  reduceMotion: boolean
}) => void | (() => void)

/**
 * Scopes anime.js to the element behind the returned ref: selectors in `setup` match only inside
 * it, and every animation and scroll observer made in `setup` is reverted when the component
 * unmounts, when `deps` change, or when the reduced-motion preference changes (then `setup` runs
 * again with the new preference).
 */
export function useAnimeScope<T extends HTMLElement>(setup: AnimeSetup<T>, deps: DependencyList = []) {
  const ref = useRef<T>(null)

  useEffect(() => {
    const root = ref.current
    if (!root) return
    const scope = createScope({
      root,
      mediaQueries: { reduceMotion: '(prefers-reduced-motion: reduce)' },
    }).add((self) => setup({ root, reduceMotion: Boolean(self?.matches.reduceMotion) }))
    return () => scope.revert()
    // `setup` is a new closure on every render; `deps` say when it really changes.
  }, deps) // oxlint-disable-line react-hooks/exhaustive-deps

  return ref
}
