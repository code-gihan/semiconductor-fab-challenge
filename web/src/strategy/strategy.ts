// A strategy in the JSON form the engine reads (crates/smt2020/src/strategy.rs, docs/strategy.md),
// and the edits the editor makes to it. Every edit returns a new strategy.
import { OPERATIONS } from './parts'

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

/** What a strategy reads about the free tool and its tool group: the same for every waiting lot. */
export type ToolMeasure = 'queue_lots' | 'setup_run' | 'batching'

export type Operation =
  | 'add'
  | 'subtract'
  | 'multiply'
  | 'divide'
  | 'power'
  | 'min'
  | 'max'
  | 'abs'
  | 'exp'
  | 'log'
  | 'floor'
  | 'if'

export type Comparison = 'less' | 'less_or_equal' | 'equal' | 'greater_or_equal' | 'greater'

/** Where an input takes its value from: a measure of the lot or the tool, a component, a number. */
export type Source = { lot: LotMeasure } | { tool: ToolMeasure } | { node: string } | { value: number }

/** What a key may read: what varies from lot to lot, a measure of the lot or a component. */
export type KeySource = { lot: LotMeasure } | { node: string }

/** A key of the start order: the smallest value first, or the largest if `largest_first`. */
export type Key = KeySource & { largest_first?: boolean }

export interface Component {
  id: string
  op: Operation
  /** Only on `if`. */
  compare?: Comparison
  in: Source[]
  /** Where the editor draws it. */
  at?: [number, number]
}

export interface Strategy {
  name?: string
  nodes: Component[]
  /** The sort keys, first first; none leaves each tool group its SMT2020 rule. */
  keys: Key[]
}

export const MAX_COMPONENTS = 32
export const MAX_KEYS = 4

/** An input that takes its value from somewhere: a component's input or a key. */
export type Target = { component: string; input: number } | { key: number }

/** Whether `source` may be a key: it varies from lot to lot. */
export const isKeySource = (source: Source): source is KeySource => 'lot' in source || 'node' in source

/** A key reading `source`, the largest first or the smallest. */
const keyOf = (source: KeySource, largestFirst: boolean | undefined): Key =>
  largestFirst ? { ...source, largest_first: true } : source

/** What `key` reads, without its order. */
const keySource = (key: Key): KeySource => ('lot' in key ? { lot: key.lot } : { node: key.node })

/** Whether component `id` reads component `other`, directly or through others. */
export function reads(strategy: Strategy, id: string, other: string): boolean {
  const inputs = new Map(strategy.nodes.map((component) => [component.id, component.in]))
  const seen = new Set<string>()
  const pending = [id]
  for (let at = pending.pop(); at !== undefined; at = pending.pop()) {
    for (const source of inputs.get(at) ?? []) {
      if (!('node' in source) || seen.has(source.node)) continue
      if (source.node === other) return true
      seen.add(source.node)
      pending.push(source.node)
    }
  }
  return false
}

/** Adds a component of `op` with its default inputs at `at`; returns the strategy and its id. */
export function addComponent(strategy: Strategy, op: Operation, at: [number, number]) {
  const taken = new Set(strategy.nodes.map((component) => component.id))
  let number = strategy.nodes.length + 1
  while (taken.has(`c${number}`)) number++
  const component: Component = {
    id: `c${number}`,
    op,
    ...(op === 'if' && { compare: 'less' as const }),
    in: OPERATIONS[op].inputs.map(({ value }) => ({ value })),
    at,
  }
  return { strategy: { ...strategy, nodes: [...strategy.nodes, component] }, id: component.id }
}

/** Removes a component: inputs that read it go back to their default numbers, keys that read it go. */
export function removeComponent(strategy: Strategy, id: string): Strategy {
  const readsIt = (source: Source) => 'node' in source && source.node === id
  return {
    ...strategy,
    nodes: strategy.nodes
      .filter((component) => component.id !== id)
      .map((component) => ({
        ...component,
        in: component.in.map((source, i) => (readsIt(source) ? { value: OPERATIONS[component.op].inputs[i].value } : source)),
      })),
    keys: strategy.keys.filter((key) => !readsIt(key)),
  }
}

/** Renames component `id` to `name`, and every input and key that reads it. */
export function renameComponent(strategy: Strategy, id: string, name: string): Strategy {
  const readsIt = (source: Source) => 'node' in source && source.node === id
  return {
    ...strategy,
    nodes: strategy.nodes.map((component) => ({
      ...component,
      id: component.id === id ? name : component.id,
      in: component.in.map((source) => (readsIt(source) ? { node: name } : source)),
    })),
    keys: strategy.keys.map((key) => (readsIt(key) ? keyOf({ node: name }, key.largest_first) : key)),
  }
}

const update = (strategy: Strategy, id: string, change: (component: Component) => Component): Strategy => ({
  ...strategy,
  nodes: strategy.nodes.map((component) => (component.id === id ? change(component) : component)),
})

export const moveComponent = (strategy: Strategy, id: string, at: [number, number]) =>
  update(strategy, id, (component) => ({ ...component, at }))

export const setComparison = (strategy: Strategy, id: string, compare: Comparison) =>
  update(strategy, id, (component) => ({ ...component, compare }))

/** Connects `source` to `target`; a key one past the last adds a key, and a key keeps its order. */
export function connect(strategy: Strategy, source: Source, target: Target): Strategy {
  if ('key' in target) {
    if (!isKeySource(source)) return strategy
    const keys = [...strategy.keys]
    keys[target.key] = keyOf(source, strategy.keys[target.key]?.largest_first)
    return { ...strategy, keys: keys.slice(0, MAX_KEYS) }
  }
  return update(strategy, target.component, (component) => ({
    ...component,
    in: component.in.map((old, i) => (i === target.input ? source : old)),
  }))
}

/** Orders the lots by key `index` with the largest value first, or the smallest. */
export const setKeyOrder = (strategy: Strategy, index: number, largestFirst: boolean): Strategy => ({
  ...strategy,
  keys: strategy.keys.map((key, i) => (i === index ? keyOf(keySource(key), largestFirst) : key)),
})

/** Disconnects `target`: a component input goes back to its default number, a key goes. */
export function disconnect(strategy: Strategy, target: Target): Strategy {
  if ('key' in target) return { ...strategy, keys: strategy.keys.filter((_, i) => i !== target.key) }
  const component = strategy.nodes.find(({ id }) => id === target.component)
  if (!component) return strategy
  return connect(strategy, { value: OPERATIONS[component.op].inputs[target.input].value }, target)
}
