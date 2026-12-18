// Strategies to start from. The queue-time critical ratio is the rule of the CQT study; the apparent
// tardiness cost, after the least setup, is the classic rule of Vepsalainen and Morton (1987), with a
// fixed look-ahead of 72 hours where the original scales the mean processing time.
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
  {
    name: 'Apparent tardiness cost',
    nodes: [
      { id: 'slack', op: 'subtract', in: [{ lot: 'due_hours' }, { lot: 'work_left_hours' }], at: [232, 24] },
      { id: 'ahead', op: 'max', in: [{ node: 'slack' }, { value: 0 }], at: [416, 24] },
      { id: 'scaled', op: 'divide', in: [{ node: 'ahead' }, { value: -72 }], at: [416, 168] },
      { id: 'urgency', op: 'exp', in: [{ node: 'scaled' }], at: [416, 312] },
      { id: 'weight', op: 'divide', in: [{ lot: 'priority' }, { lot: 'process_hours' }], at: [232, 352] },
      { id: 'atc', op: 'multiply', in: [{ node: 'weight' }, { node: 'urgency' }], at: [600, 312] },
    ],
    keys: [{ lot: 'setup_hours' }, { node: 'atc', largest_first: true }],
  },
]

/** The strategy the editor opens with. */
export const FIRST_STRATEGY = TEMPLATES[3]
