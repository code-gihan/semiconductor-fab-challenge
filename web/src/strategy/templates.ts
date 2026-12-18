// Strategies to start from. The queue-time critical ratio is the rule of the CQT study.
import type { Component, Strategy } from './strategy'

const hotFirst: Component = { id: 'hot', op: 'multiply', in: [{ lot: 'priority' }, { value: -1 }], at: [232, 24] }

export const TEMPLATES: Strategy[] = [
  { name: 'SMT2020 rules', nodes: [], keys: [] },
  {
    name: 'Hot lots first, then first come',
    nodes: [hotFirst],
    keys: [{ node: 'hot' }],
  },
  {
    name: 'Critical ratio',
    nodes: [hotFirst, { id: 'cr', op: 'divide', in: [{ lot: 'due_hours' }, { lot: 'work_left_hours' }], at: [232, 168] }],
    keys: [{ node: 'hot' }, { node: 'cr' }],
  },
  {
    name: 'Queue-time critical ratio',
    nodes: [
      hotFirst,
      { id: 'ratio', op: 'divide', in: [{ lot: 'queue_time_left_hours' }, { lot: 'queue_time_work_hours' }], at: [232, 152] },
      { id: 'late', op: 'multiply', in: [{ lot: 'queue_time_left_hours' }, { lot: 'queue_time_work_hours' }], at: [232, 296] },
      {
        id: 'qtcr',
        op: 'if',
        compare: 'greater',
        in: [{ lot: 'queue_time_left_hours' }, { value: 0 }, { node: 'ratio' }, { node: 'late' }],
        at: [416, 184],
      },
      { id: 'cr', op: 'divide', in: [{ lot: 'due_hours' }, { lot: 'work_left_hours' }], at: [416, 352] },
    ],
    keys: [{ node: 'hot' }, { lot: 'setup_hours' }, { node: 'qtcr' }, { node: 'cr' }],
  },
]

/** The strategy the editor opens with. */
export const FIRST_STRATEGY = TEMPLATES[3]
