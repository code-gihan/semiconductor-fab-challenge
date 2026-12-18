// Where the formulas of a strategy are drawn, in the canvas's own coordinates (canvas.ts): in a grid
// of places between the inputs and the output. This module brings no JointJS, so the page can place
// a strategy it opens before the editor has loaded.
import { type Component, namesIn, type Strategy } from './strategy'

/** A formula with its place, and a strategy whose every formula has one. */
export type Placed = Component & { at: [number, number] }
export type PlacedStrategy = Omit<Strategy, 'nodes'> & { nodes: Placed[] }

/** The size of a formula on the canvas. */
export const FORMULA_SIZE = { width: 232, height: 96 }

/** The canvas's grid, which formulas move on. */
export const GRID = 8

/** The place in column `column` and row `row`, as the position of a formula's top left corner. */
const place = (column: number, row: number): [number, number] => [328 + column * 264, 24 + row * 144]

/** Whether a formula at `at` would overlap a formula at one of the places `taken`. */
const covered = (taken: [number, number][], [x, y]: [number, number]) =>
  taken.some(([a, b]) => Math.abs(x - a) < FORMULA_SIZE.width + 16 && Math.abs(y - b) < FORMULA_SIZE.height + 16)

/**
 * The strategy with every formula placed. A formula without a place goes to the column of its depth,
 * so that wires run left to right: column 0 if it reads no formula, else one right of the deepest it
 * reads. There it takes the first row no formula covers.
 */
export function positioned(strategy: Strategy): PlacedStrategy {
  const reads = new Map(strategy.nodes.map(({ id, formula }) => [id, namesIn(formula)]))
  const depths = new Map<string, number>()
  const depth = (id: string): number => {
    let found = depths.get(id)
    if (found === undefined) {
      // Set before the formulas it reads, so that a formula that reads itself ends the search.
      depths.set(id, 0)
      found = Math.max(0, ...(reads.get(id) ?? []).filter((name) => reads.has(name)).map((name) => depth(name) + 1))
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

/**
 * The first place for a new formula that no other formula covers, down the first column, so that the
 * drawing grows in height and keeps its scale.
 */
export function freePosition(strategy: Strategy): [number, number] {
  const taken = positioned(strategy).nodes.map(({ at }) => at)
  // A formula covers at most two places of a column, so one of the first 2n + 1 is free.
  for (let row = 0; ; row++) {
    const at = place(0, row)
    if (!covered(taken, at)) return at
  }
}

/** `at`, or the first point below it where formula `id` covers no other formula. */
export function clearOf(strategy: Strategy, id: string, [x, y]: [number, number]): [number, number] {
  const taken = positioned(strategy).nodes.flatMap((component) => (component.id === id ? [] : [component.at]))
  while (covered(taken, [x, y])) y += GRID
  return [x, y]
}
