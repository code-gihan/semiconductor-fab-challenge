// The parts a strategy is built from, with the words the editor shows for them. The names are the
// engine's (crates/smt2020/src/strategy.rs).
import type { Comparison, LotMeasure, Operation, Source, Strategy, ToolMeasure } from './strategy'

interface Measure {
  label: string
  description: string
}

/** The first input: what the strategy reads about each waiting lot when a tool is free. */
export const LOT_MEASURES: Record<LotMeasure, Measure> = {
  priority: { label: 'Priority', description: '10 for a regular lot, 20 for a hot lot, 30 for a super hot lot.' },
  wafers: { label: 'Wafers', description: 'Wafers in the lot.' },
  waiting_hours: { label: 'Waiting (h)', description: 'Hours since the lot arrived at this tool group.' },
  age_hours: { label: 'Age (h)', description: 'Hours since the lot was released: its cycle time so far.' },
  setup_hours: { label: 'Setup (h)', description: 'Hours of setup the free tool needs before this lot; 0 if none.' },
  process_hours: { label: 'Process (h)', description: 'Raw processing hours of this step.' },
  work_left_hours: { label: 'Work left (h)', description: 'Raw processing hours from this step to the end of the route.' },
  steps_left: { label: 'Steps left', description: 'Steps from this one to the end of the route, this one included.' },
  due_hours: { label: 'Due in (h)', description: 'Hours until the due date; negative once the lot is late.' },
  in_queue_time: { label: 'In queue time', description: '1 inside a critical queue time segment, 0 outside.' },
  queue_time_left_hours: {
    label: 'QT left (h)',
    description: 'Hours until the segment’s last step must start; negative once violated, infinite outside a segment.',
  },
  queue_time_work_hours: {
    label: 'QT work (h)',
    description: 'Raw processing hours from this step through the segment’s last step; 0 outside a segment.',
  },
}

/**
 * The second input: what the strategy reads about the free tool and its tool group. It is the same
 * for every waiting lot, so it chooses a rule by the situation, through an If, and is never a key.
 */
export const TOOL_MEASURES: Record<ToolMeasure, Measure> = {
  queue_lots: { label: 'Queue (lots)', description: 'Lots waiting at this tool group, whether this tool may take them or not.' },
  setup_run: { label: 'Setup run (lots)', description: 'Lots this tool has started since its last setup.' },
  batching: { label: 'Batching', description: '1 at a tool group that processes batches, 0 elsewhere.' },
}

interface OperationPart {
  label: string
  /** The component's title on the canvas. */
  title: string
  description: string
  /** Each input's name and the number it takes while nothing is connected. */
  inputs: { name: string; value: number }[]
}

const pair = (b: number) => [
  { name: 'A', value: 0 },
  { name: 'B', value: b },
]
const one = (a: number) => [{ name: 'A', value: a }]

/** The components between the input and the output. */
export const OPERATIONS: Record<Operation, OperationPart> = {
  add: { label: 'Add', title: 'A + B', description: 'The sum of A and B.', inputs: pair(0) },
  subtract: { label: 'Subtract', title: 'A − B', description: 'A minus B.', inputs: pair(0) },
  multiply: { label: 'Multiply', title: 'A × B', description: 'A times B, such as a measure times a weight.', inputs: pair(1) },
  divide: { label: 'Divide', title: 'A ÷ B', description: 'A divided by B, such as time left per hour of work.', inputs: pair(1) },
  power: { label: 'Power', title: 'A ^ B', description: 'A to the power B, such as a square root with B = 0.5.', inputs: pair(1) },
  min: { label: 'Min', title: 'min(A, B)', description: 'The smaller of A and B.', inputs: pair(0) },
  max: { label: 'Max', title: 'max(A, B)', description: 'The larger of A and B.', inputs: pair(0) },
  abs: { label: 'Abs', title: '|A|', description: 'A without its sign.', inputs: one(0) },
  exp: { label: 'Exp', title: 'exp(A)', description: 'e to the power A, as in the apparent tardiness cost.', inputs: one(0) },
  log: { label: 'Log', title: 'ln(A)', description: 'The natural logarithm of A; not a number below 0.', inputs: one(1) },
  floor: { label: 'Floor', title: 'floor(A)', description: 'A rounded down to a whole number, such as whole days.', inputs: one(0) },
  if: {
    label: 'If',
    title: 'If',
    description: 'Then if A compared with B holds, else Else.',
    inputs: [
      { name: 'A', value: 0 },
      { name: 'B', value: 0 },
      { name: 'Then', value: 1 },
      { name: 'Else', value: 0 },
    ],
  },
}

export const COMPARISONS: Record<Comparison, string> = {
  less: '<',
  less_or_equal: '≤',
  equal: '=',
  greater_or_equal: '≥',
  greater: '>',
}

/** The output: the order in which the free tool takes the waiting lots. */
export const ORDER = {
  description:
    'The free tool starts the lot with the smallest first key. Lots that tie go by the next key, then by arrival.',
  empty: 'No key: each tool group keeps its own SMT2020 rule.',
  key: (index: number, largestFirst?: boolean) => `${index === 0 ? 'Sort by' : 'then by'}${largestFirst ? ' largest' : ''}`,
}

/** How the editor names a source: the measure, the component or the number. */
export function sourceName(source: Source) {
  if ('lot' in source) return LOT_MEASURES[source.lot].label
  if ('tool' in source) return TOOL_MEASURES[source.tool].label
  return 'node' in source ? source.node : String(source.value)
}

/** The start order in words: "Sort by …, then by largest …", or that each tool group keeps its rule. */
export const orderInWords = ({ keys }: Strategy) =>
  keys.length > 0
    ? keys.map((key, index) => `${ORDER.key(index, key.largest_first)} ${sourceName(key)}`).join(', ')
    : ORDER.empty
