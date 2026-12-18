import { useEffect, useState } from 'react'
import { CountUp } from '../../../../components/CountUp'
import { millions, oneDecimal, percent, twoDecimals, whole } from '../../../../components/lab/format'
import lab from '../../../../components/lab/lab.module.css'
import { anchors, site } from '../../../../content/site'
import { riseIn } from '../../../../effects/motion'
import { useAnimeScope } from '../../../../effects/useAnimeScope'
import type { FabResult, FabWeek } from '../../../../engine/fabMessages'
import { useFabWorker } from '../../../../engine/useFabWorker'
import { orderInWords } from '../../../../strategy/parts'
import { ruleOf, type Strategy } from '../../../../strategy/strategy'
import styles from './FabLab.module.css'
import { WipChart } from './WipChart'

const WEEK_OPTIONS = [4, 13, 26, 52]

const BOTTLENECKS = 5

const violatedShare = (week: FabWeek) => (week.queueTimes ? (100 * week.queueTimeViolations) / week.queueTimes : 0)

/** The tool groups with the longest mean queues, longest first. */
function bottlenecks({ toolGroups }: FabResult) {
  return toolGroups.tool_group
    .map((name, i) => ({ name, queue: toolGroups.queue_mean_lots[i], utilization: toolGroups.utilization_percent[i] }))
    .sort((a, b) => b.queue - a.queue)
    .slice(0, BOTTLENECKS)
}

/**
 * The SMT2020 fab, built on des-engine as DEVS models and compiled to WebAssembly, runs the
 * visitor's strategy on dataset 1, which the engine carries, and runs it again whenever the rule
 * or the settings change. Each week appears as it is simulated; the reports follow the run.
 */
export function FabLab({ strategy }: { strategy: Strategy }) {
  const { dataset, running, weeks, result, error, run } = useFabWorker()
  const [weekCount, setWeekCount] = useState(13)
  const [seed, setSeed] = useState(1)

  const last = weeks.at(-1)
  const fab = result?.fab

  const ref = useAnimeScope<HTMLElement>(({ root, reduceMotion }) => {
    if (reduceMotion) return
    riseIn(root, ['h2', '[data-intro]', '[data-panel]'])
  })

  // Moving a formula or naming the strategy changes no lot's place: the fab runs again only for a new rule.
  const ready = dataset !== undefined
  const rule = ruleOf(strategy)
  useEffect(() => {
    if (ready) run({ weeks: weekCount, seed, strategy: rule })
  }, [ready, rule, weekCount, seed, run])

  // Said once as a run starts and once as it ends: the weeks in between are on the chart.
  const status = !dataset
    ? 'Loading the engine…'
    : running
      ? `Running ${running.weeks} weeks…`
      : result
        ? `${millions(result.transitions)} DEVS transitions in ${oneDecimal(result.elapsedMs / 1_000)} s; ` +
          `${whole(result.memoryBytes / 1e6)} MB of WebAssembly memory`
        : 'SMT2020 on des-engine, WebAssembly'

  return (
    <section ref={ref} id={anchors.fab} className={lab.section} aria-labelledby="fab-title">
      <div className={lab.column}>
        <h2 id="fab-title">Run the fab</h2>
        <p className={lab.intro} data-intro>
          The SMT2020 fab, its tools, lots and routes as DEVS models on des-engine, runs here in
          WebAssembly. It runs your strategy on dataset 1, the fab the ranking scores, again with every
          change, so you see at once what the change does to the queue times.
        </p>

        <div className={lab.panel} data-panel>
          <div className={styles.strategy}>
            <h3>Your strategy: {strategy.name || 'Unnamed'}</h3>
            <p className={styles.order}>{orderInWords(strategy)}</p>
          </div>

          <div className={lab.readout}>
            <div className={lab.headline}>
              <strong>{last ? <CountUp value={violatedShare(last)} format={percent} /> : '–'}</strong>
              <span className={lab.unit}>of critical queue times violated</span>
            </div>
            <dl className={lab.figures}>
              <div>
                <dt>Lots released</dt>
                <dd>{fab ? whole(fab.released[0]) : '–'}</dd>
              </div>
              <div>
                <dt>Lots completed</dt>
                <dd>{fab ? whole(fab.completed[0]) : '–'}</dd>
              </div>
              <div>
                <dt>Mean WIP</dt>
                <dd>{fab ? `${whole(fab.wip_mean_lots[0])} lots` : '–'}</dd>
              </div>
              <div>
                <dt>Mean cycle time</dt>
                <dd>{fab ? `${oneDecimal(fab.cycle_time_mean_days[0])} days` : '–'}</dd>
              </div>
              <div>
                <dt>Flow factor</dt>
                <dd>{fab ? twoDecimals(fab.flow_factor_mean[0]) : '–'}</dd>
              </div>
              <div>
                <dt>On-time delivery</dt>
                <dd>{fab ? percent(fab.on_time_percent[0]) : '–'}</dd>
              </div>
            </dl>
            <WipChart weeks={weeks} span={running?.weeks ?? result?.request.weeks ?? weekCount} />
            {weeks.length > 0 && (
              <details className={styles.weeks}>
                <summary>Every week</summary>
                <table className={lab.table}>
                  <thead>
                    <tr>
                      <th scope="col">Week</th>
                      <th scope="col">Lots in the fab</th>
                      <th scope="col">Released</th>
                      <th scope="col">Completed</th>
                      <th scope="col">Queue times violated</th>
                    </tr>
                  </thead>
                  <tbody>
                    {weeks.map((week, i) => (
                      <tr key={week.day}>
                        <th scope="row">{i + 1}</th>
                        <td>{whole(week.wip)}</td>
                        <td>{whole(week.released)}</td>
                        <td>{whole(week.completed)}</td>
                        <td>{percent(violatedShare(week))}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </details>
            )}
          </div>

          <div className={lab.controls}>
            <p className={styles.dataset}>
              {dataset
                ? `${dataset.name}: ${whole(dataset.toolGroups)} tool groups, ${whole(dataset.tools)} tools, ` +
                  `${dataset.products.length} products`
                : 'Loading the fab…'}
            </p>
            <details className={styles.advanced}>
              <summary>Advanced settings</summary>
              <label className={lab.control}>
                <span>Run length</span>
                <select value={weekCount} onChange={(e) => setWeekCount(Number(e.target.value))}>
                  {WEEK_OPTIONS.map((n) => (
                    <option key={n} value={n}>
                      {n} weeks
                    </option>
                  ))}
                </select>
              </label>
              <label className={lab.control}>
                <span>Seed</span>
                <input
                  type="number"
                  min={1}
                  max={9_999}
                  value={seed}
                  onChange={(e) => setSeed(Math.max(1, Math.trunc(e.target.valueAsNumber) || 1))}
                />
              </label>
            </details>
            <p className={lab.version} role="status">
              {status}
            </p>
          </div>
        </div>

        <p className={lab.hint} data-intro>
          The fab is dataset 1 of the{' '}
          <a className="link" href={site.smt2020Data}>
            SMT2020 testbed
          </a>
          , high volume and low mix. It runs on your device.
        </p>
        {error && (
          <p className={lab.error} role="alert">
            {error}
          </p>
        )}

        {result && (
          <div className={styles.reports}>
            <div>
              <h3>Queue times by product</h3>
              <table className={lab.table}>
                <thead>
                  <tr>
                    <th scope="col">Product</th>
                    <th scope="col">Segments</th>
                    <th scope="col">Violated</th>
                    <th scope="col">Mean violation</th>
                  </tr>
                </thead>
                <tbody>
                  {result.queueTimes.product.map((product, i) => (
                    <tr key={product}>
                      <th scope="row">{product}</th>
                      <td>{whole(result.queueTimes.segments[i])}</td>
                      <td>{percent(result.queueTimes.violated_percent[i])}</td>
                      <td>{twoDecimals(result.queueTimes.violation_mean_hours[i])} h</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <div>
              <h3>Longest queues</h3>
              <table className={lab.table}>
                <thead>
                  <tr>
                    <th scope="col">Tool group</th>
                    <th scope="col">Mean queue</th>
                    <th scope="col">Utilization</th>
                  </tr>
                </thead>
                <tbody>
                  {bottlenecks(result).map(({ name, queue, utilization }) => (
                    <tr key={name}>
                      <th scope="row">{name}</th>
                      <td>{oneDecimal(queue)} lots</td>
                      <td>{percent(utilization)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}
      </div>
    </section>
  )
}
