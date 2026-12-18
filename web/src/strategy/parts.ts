// The parts a strategy is built from, with the words the editor shows for them. The names are the
// engine's (crates/smt2020/src/strategy.rs).
import type { Comparison, Measure, Operation, Source, Strategy } from './strategy'

/** The input: what the strategy reads about each waiting lot when a tool is free. */
export const MEASURES: Record<Measure, { label: string; description: string }> = {
  priority: { label: 'Priority', description: '10 for a regular lot, 20 for a hot lot, 30 for a super hot lot.' },
  wafers: { label: 'Wafers', description: 'Wafers in the lot.' },
  waiting_hours: { label: 'Waiting (h)', description: 'Hours since the lot arrived at this tool group.' },
  setup_hours: { label: 'Setup (h)', description: 'Hours of setup the free tool needs before this lot; 0 if none.' },
  process_hours: { label: 'Process (h)', description: 'Raw processing hours of this step.' },
  work_left_hours: { label: 'Work left (h)', description: 'Raw processing hours from this step to the end of the route.' },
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

/** The components between the input and the output. */
export const OPERATIONS: Record<Operation, OperationPart> = {
  add: { label: 'Add', title: 'A + B', description: 'The sum of A and B.', inputs: pair(0) },
  subtract: { label: 'Subtract', title: 'A − B', description: 'A minus B.', inputs: pair(0) },
  multiply: { label: 'Multiply', title: 'A × B', description: 'A times B, such as a measure times a weight.', inputs: pair(1) },
  divide: { label: 'Divide', title: 'A ÷ B', description: 'A divided by B, such as time left per hour of work.', inputs: pair(1) },
  min: { label: 'Min', title: 'min(A, B)', description: 'The smaller of A and B.', inputs: pair(0) },
  max: { label: 'Max', title: 'max(A, B)', description: 'The larger of A and B.', inputs: pair(0) },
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
  key: (index: number) => (index === 0 ? 'Sort by' : 'then by'),
}

/** How the editor names a source: the measure, the component or the number. */
export const sourceName = (source: Source) =>
  'lot' in source ? MEASURES[source.lot].label : 'node' in source ? source.node : String(source.value)

/** The start order in words: "Sort by …, then by …", or that each tool group keeps its rule. */
export const orderInWords = ({ keys }: Strategy) =>
  keys.length > 0 ? keys.map((key, index) => `${ORDER.key(index)} ${sourceName(key)}`).join(', ') : ORDER.empty
