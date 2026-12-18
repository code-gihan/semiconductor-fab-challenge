// The ranking: every author's best strategy on the ranked scenario, as the ranking tool writes it
// (crates/ranking) to the repository's `leaderboard` branch, and the way a strategy is submitted.
import { useEffect, useState } from 'react'
import { site } from '../content/site'
import type { Strategy } from '../strategy/strategy'

/** The runs every strategy is ranked on: one with each seed. */
export interface Scenario {
  dataset: string
  days: number
  warmupDays: number
  seeds: number[]
  /** The most lots a fab that keeps flowing holds on average, finished or not: over it, lots pile up. */
  wipLimitLots: number
}

/** A strategy's run with one seed. */
export interface Run {
  seed: number
  queueTimeViolatedPercent: number
  queueTimes: number
  wipMeanLots: number
  cycleTimeDays: number
  onTimePercent: number
}

export interface Entry {
  name: string
  /** The GitHub login of the author. */
  author: string
  /** The issue the strategy was submitted in. */
  issue: number
  submitted: string
  /** The score, the mean over the runs: critical queue time segments violated, in percent. */
  queueTimeViolatedPercent: number
  /** The sample standard deviation of the violations over the runs. */
  queueTimeViolatedSd: number
  /** Critical queue time segments counted, over all the runs. */
  queueTimes: number
  /** Lots in the fab on average, finished or not: whether the fab flows. */
  wipMeanLots: number
  /** Of the lots that finished. */
  cycleTimeDays: number
  onTimePercent: number
  runs: Run[]
  strategy: Strategy
}

/** Best first: the strategies that keep the fab flowing, then the others. */
export interface Leaderboard {
  scenario: Scenario
  entries: Entry[]
}

/** Whether the fab kept flowing under the entry's strategy, as the ranking tool decides it. */
export const flows = (scenario: Scenario, entry: Entry) => entry.wipMeanLots <= scenario.wipLimitLots

/** Reads the ranking once; it changes only when a strategy is ranked. */
export function useLeaderboard() {
  const [state, setState] = useState<{ leaderboard?: Leaderboard; error?: string }>({})
  useEffect(() => {
    const controller = new AbortController()
    fetch(site.leaderboard, { signal: controller.signal })
      .then((response) => {
        if (!response.ok) throw new Error(`The ranking could not be read (HTTP ${response.status}).`)
        return response.json() as Promise<Leaderboard>
      })
      .then(
        (leaderboard) => setState({ leaderboard }),
        (error: unknown) => {
          if (!controller.signal.aborted) setState({ error: error instanceof Error ? error.message : String(error) })
        },
      )
    return () => controller.abort()
  }, [])
  return state
}

/** Opens the repository's "Strategy" issue form with the strategy filled in. */
export function submission(strategy: Strategy) {
  const url = new URL(site.submit)
  url.searchParams.set('template', 'strategy.yml')
  url.searchParams.set('title', `Strategy: ${strategy.name || 'Unnamed'}`)
  url.searchParams.set('strategy', JSON.stringify(strategy))
  return url.href
}
