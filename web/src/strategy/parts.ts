// The names a formula reads, with what they mean, and the words for the start order. The names are
// the engine's (crates/smt2020/src/strategy.rs).
import type { LotMeasure, Strategy, ToolMeasure } from './strategy'

/** What the strategy reads about each waiting lot when a tool is free. */
export const LOT_MEASURES: Record<LotMeasure, string> = {
  priority: '10 for a regular lot, 20 for a hot lot, 30 for a super hot lot.',
  wafers: 'Wafers in the lot.',
  waiting_hours: 'Hours since the lot arrived at this tool group.',
  age_hours: 'Hours since the lot was released: its cycle time so far.',
  setup_hours: 'Hours of setup the free tool needs before this lot; 0 if none.',
  process_hours: 'Raw processing hours of this step.',
  work_left_hours: 'Raw processing hours from this step to the end of the route.',
  steps_left: 'Steps from this one to the end of the route, this one included.',
  due_hours: 'Hours until the due date; negative once the lot is late.',
  in_queue_time: '1 inside a critical queue time segment, 0 outside.',
  queue_time_left_hours: 'Hours until the segment’s last step must start; negative once violated, infinite outside a segment.',
  queue_time_work_hours: 'Raw processing hours from this step through the segment’s last step; 0 outside a segment.',
  next_queue_per_tool: 'Lots waiting at the tool group of the next step, per tool there; 0 at the last step.',
  segment_queue_per_tool:
    'If this step opens a critical queue time segment: the most lots inside a segment waiting at one tool group of it, per tool there; else 0.',
}

/**
 * What the strategy reads about the free tool and its tool group. It is the same for every waiting
 * lot, so a formula reads it to choose a rule by the situation, as in `if(queue_lots > 20, …, …)`.
 */
export const TOOL_MEASURES: Record<ToolMeasure, string> = {
  queue_lots: 'Lots waiting at this tool group, whether this tool may take them or not.',
  setup_run: 'Lots this tool has started since its last setup.',
  batching: '1 at a tool group that processes batches, 0 elsewhere.',
}

/** What a formula may hold besides names. */
export const FORMULA_HELP = '+ − * / ^ · < <= == >= > give 1 or 0 · min max abs exp log floor · if(condition, then, else)'

/** The output: the order in which the free tool takes the waiting lots, and which lots wait. */
export const ORDER = {
  empty: 'No key: each tool group keeps its own SMT2020 rule',
  /** The words for key `index`, by which lots that tie on the keys before it go. */
  key: (index: number) => (index === 0 ? 'Sort by' : 'then by'),
  direction: (largestFirst?: boolean) => (largestFirst ? 'largest first' : 'smallest first'),
  hold: (by?: string) => (by ? `Hold while ${by} ≠ 0` : 'Hold while…'),
  holdMeaning: 'A lot waits while this is not 0.',
}

/**
 * The start order in words: "Sort by …, then by … largest first", or that each tool group keeps its
 * rule, and the hold.
 */
export function orderInWords({ keys, hold }: Strategy) {
  const order =
    keys.length > 0
      ? keys.map((key, index) => `${ORDER.key(index)} ${key.by}${key.largest_first ? ' largest first' : ''}`).join(', ')
      : ORDER.empty
  return hold ? `${order}, and a lot waits while ${hold} is not 0` : order
}
