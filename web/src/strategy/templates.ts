// Strategies to start from. The queue-time critical ratio is the rule of the CQT study, and with a
// stop it also holds a lot at the first step of a segment while the segment's queues are long, as
// the study's stopping strategy does; the apparent tardiness cost, after the least setup, is the
// classic rule of Vepsalainen and Morton (1987), with a fixed look-ahead of 72 hours where the
// original scales the mean processing time.
import type { Component, Strategy } from './strategy'

const criticalRatio: Component = { id: 'cr', formula: 'due_hours / work_left_hours', at: [328, 168] }
const queueTimeCriticalRatio: Component = {
  id: 'qtcr',
  formula:
    'if(queue_time_left_hours > 0, queue_time_left_hours / queue_time_work_hours, queue_time_left_hours * queue_time_work_hours)',
  at: [328, 24],
}
const queueTimeKeys: Strategy['keys'] = [
  { by: 'priority', largest_first: true },
  { by: 'setup_hours' },
  { by: 'qtcr' },
  { by: 'cr' },
]

export const TEMPLATES: Strategy[] = [
  { name: 'SMT2020 rules', nodes: [], keys: [] },
  {
    name: 'Hot lots first, then first come',
    nodes: [],
    keys: [{ by: 'priority', largest_first: true }],
  },
  {
    name: 'Critical ratio',
    nodes: [criticalRatio],
    keys: [{ by: 'priority', largest_first: true }, { by: 'cr' }],
  },
  {
    name: 'Queue-time critical ratio',
    nodes: [queueTimeCriticalRatio, criticalRatio],
    keys: queueTimeKeys,
  },
  {
    name: 'Queue-time critical ratio with a stop',
    nodes: [
      queueTimeCriticalRatio,
      criticalRatio,
      { id: 'full', formula: '(segment_queue_per_tool > 1) * (in_queue_time == 0)', at: [328, 312] },
    ],
    keys: queueTimeKeys,
    hold: 'full',
  },
  {
    name: 'Apparent tardiness cost',
    nodes: [
      { id: 'slack', formula: 'due_hours - work_left_hours', at: [328, 24] },
      { id: 'atc', formula: 'priority / process_hours * exp(max(slack, 0) / -72)', at: [328, 168] },
    ],
    keys: [{ by: 'setup_hours' }, { by: 'atc', largest_first: true }],
  },
]

/** The strategy the editor opens with. */
export const FIRST_STRATEGY = TEMPLATES[3]
