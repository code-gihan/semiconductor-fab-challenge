// A strategy in the JSON form the engine reads (crates/smt2020/src/strategy.rs, docs/strategy.md),
// and the edits the editor makes to it. Every edit returns a new strategy; the engine checks it.

/** What a strategy reads about a waiting lot. */
export type LotMeasure =
  | 'priority'
  | 'wafers'
  | 'waiting_hours'
  | 'age_hours'
  | 'setup_hours'
  | 'process_hours'
  | 'work_left_hours'
  | 'steps_left'
  | 'due_hours'
  | 'in_queue_time'
  | 'queue_time_left_hours'
  | 'queue_time_work_hours'
  | 'next_queue_per_tool'
  | 'segment_queue_per_tool'

/** What a strategy reads about the free tool and its tool group: the same for every waiting lot. */
export type ToolMeasure = 'queue_lots' | 'setup_run' | 'batching'

/** A named formula of measures, numbers and other formulas. */
export interface Component {
  id: string
  formula: string
  /** Where the editor draws it. */
  at?: [number, number]
}

/** A key of the start order: a lot measure or a formula, the smallest value first unless `largest_first`. */
export interface Key {
  by: string
  largest_first?: boolean
}

export interface Strategy {
  name?: string
  nodes: Component[]
  /** The sort keys, first first; none leaves each tool group its SMT2020 rule. */
  keys: Key[]
  /** A lot measure or a formula: a lot waits while it is a number other than 0. */
  hold?: string
}

export const MAX_COMPONENTS = 32
export const MAX_KEYS = 4

/** The numbers and names of a formula, numbers first so that `1e5` stays one number. */
const TOKENS = /(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?|([A-Za-z_]\w*)/g

/** The names a formula reads: measures, other formulas and functions. */
export const namesIn = (formula: string) => [...formula.matchAll(TOKENS)].flatMap(([, name]) => (name ? [name] : []))

/** `formula` with the name `from` read as `to`. */
const renamed = (formula: string, from: string, to: string) =>
  formula.replace(TOKENS, (token, name: string | undefined) => (name === from ? to : token))

/** The formulas that read formula `id`. */
export const readersOf = (strategy: Strategy, id: string) =>
  strategy.nodes.filter((component) => component.id !== id && namesIn(component.formula).includes(id)).map(({ id }) => id)

/** `base`, or `base` with the first number that makes it a name no formula has. */
export function freeName(strategy: Strategy, base: string) {
  const taken = new Set(strategy.nodes.map(({ id }) => id))
  if (!taken.has(base)) return base
  let number = 2
  while (taken.has(`${base}${number}`)) number++
  return `${base}${number}`
}

/** Adds `component`. */
export const addComponent = (strategy: Strategy, component: Component): Strategy => ({
  ...strategy,
  nodes: [...strategy.nodes, component],
})

/** Gives formula `id` the name `name` and the formula `formula`; what read it by its old name reads the new one. */
export function defineComponent(strategy: Strategy, id: string, name: string, formula: string): Strategy {
  const rename = (text: string) => (name === id ? text : renamed(text, id, name))
  return {
    ...strategy,
    nodes: strategy.nodes.map((component) =>
      component.id === id ? { ...component, id: name, formula } : { ...component, formula: rename(component.formula) },
    ),
    keys: strategy.keys.map((key) => (key.by === id ? { ...key, by: name } : key)),
    ...(strategy.hold === id && { hold: name }),
  }
}

/** Removes formula `id`, the keys that sort by it and the hold that reads it. */
export const removeComponent = (strategy: Strategy, id: string): Strategy => {
  const removed = {
    ...strategy,
    nodes: strategy.nodes.filter((component) => component.id !== id),
    keys: strategy.keys.filter((key) => key.by !== id),
  }
  return strategy.hold === id ? removeHold(removed) : removed
}

export const moveComponent = (strategy: Strategy, id: string, at: [number, number]): Strategy => ({
  ...strategy,
  nodes: strategy.nodes.map((component) => (component.id === id ? { ...component, at } : component)),
})

/** Sorts by `by` as key `index`, the smallest first; one past the last key adds a key. */
export function setKey(strategy: Strategy, index: number, by: string): Strategy {
  const keys = [...strategy.keys]
  keys[index] = { by }
  return { ...strategy, keys: keys.slice(0, MAX_KEYS) }
}

/** Holds a lot while `by` is not 0. */
export const setHold = (strategy: Strategy, by: string): Strategy => ({ ...strategy, hold: by })

export function removeHold(strategy: Strategy): Strategy {
  const { hold: _, ...rest } = strategy
  return rest
}

export const removeKey = (strategy: Strategy, index: number): Strategy => ({
  ...strategy,
  keys: strategy.keys.filter((_, i) => i !== index),
})

/** Turns key `index` from the smallest first to the largest first, or back. */
export const flipKey = (strategy: Strategy, index: number): Strategy => ({
  ...strategy,
  keys: strategy.keys.map((key, i) => (i === index ? { by: key.by, ...(!key.largest_first && { largest_first: true }) } : key)),
})

/** What decides which lot starts, without where the formulas are drawn or what the strategy is called. */
export const ruleOf = ({ nodes, keys, hold }: Strategy) =>
  JSON.stringify({ nodes: nodes.map(({ id, formula }) => ({ id, formula })), keys, hold })

/** A formula as the editor writes it: `name = formula`. */
export const definitionOf = ({ id, formula }: Component) => `${id} = ${formula}`

const DEFINITION = /^\s*([A-Za-z_]\w*)\s*=(?!=)([\s\S]*)$/

/** A formula written as `name = formula`, or only the formula. */
export function readDefinition(text: string): { name?: string; formula: string } {
  const found = DEFINITION.exec(text)
  return found ? { name: found[1], formula: found[2].trim() } : { formula: text.trim() }
}
