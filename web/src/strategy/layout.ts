// Where the components of a strategy are drawn, in the canvas's own coordinates (canvas.ts): in a
// grid of places between the inputs and the output. This module brings no JointJS, so the page can
// place a strategy it opens before the editor has loaded.
import type { Component, Strategy } from './strategy'

/** A component with its place, and a strategy whose every component has one. */
export type Placed = Component & { at: [number, number] }
export type PlacedStrategy = Omit<Strategy, 'nodes'> & { nodes: Placed[] }

/** The place in column `column` and row `row`, as the position of a component's top left corner. */
const place = (column: number, row: number): [number, number] => [232 + column * 184, 24 + row * 176]

/** Whether a component at `at` would overlap a component at one of the places `taken`. */
const covered = (taken: [number, number][], [x, y]: [number, number]) =>
  taken.some(([a, b]) => Math.abs(x - a) < 160 && Math.abs(y - b) < 160)

/**
 * The strategy with every component placed. A component without a place goes to the column of its
 * depth, so that wires run left to right: column 0 if it reads no component, else one right of the
 * deepest it reads. There it takes the first row no component covers.
 */
export function positioned(strategy: Strategy): PlacedStrategy {
  const inputs = new Map(strategy.nodes.map((component) => [component.id, component.in]))
  const depths = new Map<string, number>()
  const depth = (id: string): number => {
    let found = depths.get(id)
    if (found === undefined) {
      found = Math.max(0, ...(inputs.get(id) ?? []).map((source) => ('node' in source ? depth(source.node) + 1 : 0)))
      depths.set(id, found)
    }
    return found
  }
  const taken = strategy.nodes.flatMap(({ at }) => (at ? [at] : []))
  const nodes = strategy.nodes.map((component): Placed => {
    if (component.at) return { ...component, at: component.at }
    let row = 0
    while (covered(taken, place(depth(component.id), row))) row++
    const at = place(depth(component.id), row)
    taken.push(at)
    return { ...component, at }
  })
  return { ...strategy, nodes }
}

/** The first place for a new component that no other component covers, three to a row. */
export function freePosition(strategy: Strategy): [number, number] {
  const taken = positioned(strategy).nodes.map(({ at }) => at)
  // A component covers at most four places, so one of the first 4n + 1 is free.
  for (let index = 0; ; index++) {
    const at = place(index % 3, Math.floor(index / 3))
    if (!covered(taken, at)) return at
  }
}
