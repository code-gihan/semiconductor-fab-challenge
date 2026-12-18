import { type ChangeEvent, type FormEvent, useState } from 'react'
import { CountUp } from '../../../../components/CountUp'
import { millions, oneDecimal, percent, twoDecimals, whole } from '../../../../components/lab/format'
import lab from '../../../../components/lab/lab.module.css'
import { anchors, site } from '../../../../content/site'
import { riseIn } from '../../../../effects/motion'
import { useAnimeScope } from '../../../../effects/useAnimeScope'
import type { FabResult, FabWeek } from '../../../../engine/fabMessages'
import { useFabWorker } from '../../../../engine/useFabWorker'
import styles from './FabLab.module.css'
import { WipChart } from './WipChart'

const WEEK_OPTIONS = [4, 13, 26, 52]

/**
 * The strategies to try, each a lot ranking every tool group applies, until the logic editor lets
 * visitors build their own.
 */
const STRATEGIES: { name: string; description: string; ranks: string[] | null }[] = [
  {
    name: 'SMT2020 rules',
    description: 'Each tool group picks lots by the rules the dataset gives it.',
    ranks: null,
  },
  {
    name: 'Critical ratio',
    description: 'Hot lots first, then the lot with the least time to its due date for the work it has left.',
    ranks: ['priority', 'critical_ratio'],
  },
  {
    name: 'Queue-time critical ratio',
    description: 'Hot lots first, then the least setup, then the lots closest to breaking a queue time.',
    ranks: ['priority', 'least_setup', 'queue_time_critical_ratio', 'critical_ratio'],
  },
]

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
 * The SMT2020 fab, built on des-engine as DEVS models and compiled to WebAssembly, runs on a model
 * folder the visitor chooses. Each week appears as it is simulated; the reports follow the run.
 */
export function FabLab() {
  const { ready, dataset, loading, running, weeks, result, error, load, run } = useFabWorker()
  const [weekCount, setWeekCount] = useState(13)
  const [strategy, setStrategy] = useState(0)
  const [seed, setSeed] = useState(1)

  const busy = loading || running !== undefined
  const last = weeks.at(-1)
  const fab = result?.fab

  const ref = useAnimeScope<HTMLElement>(({ root, reduceMotion }) => {
    if (reduceMotion) return
    riseIn(root, ['h2', '[data-intro]', '[data-panel]'])
  })

  const choose = (event: ChangeEvent<HTMLInputElement>) => {
    load(Array.from(event.currentTarget.files ?? []))
    // Choosing the same folder again reads it again.
    event.currentTarget.value = ''
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    run({ weeks: weekCount, seed, ranks: STRATEGIES[strategy].ranks })
  }

  // Said once as a run starts and once as it ends: the weeks in between are on the button.
  const status = !ready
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
          WebAssembly. Pick a strategy for how tool groups choose their next lot, run it on a model
          folder from the SMT2020 data, and see what it does to the queue times.
        </p>

        <form className={lab.panel} onSubmit={submit} data-panel>
          <div className={styles.strategy} role="radiogroup" aria-labelledby="fab-strategy">
            <h3 id="fab-strategy">Your strategy</h3>
            {STRATEGIES.map(({ name, description }, i) => (
              <label key={name} className={styles.choice}>
                <input
                  type="radio"
                  name="strategy"
                  value={i}
                  checked={strategy === i}
                  disabled={busy}
                  onChange={() => setStrategy(i)}
                  aria-labelledby={`fab-strategy-${i}`}
                  aria-describedby={`fab-strategy-${i}-description`}
                />
                <strong id={`fab-strategy-${i}`}>{name}</strong>
                <span id={`fab-strategy-${i}-description`}>{description}</span>
              </label>
            ))}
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
                <table className={styles.table}>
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
            <div className={styles.model}>
              <label className={`button button-light ${styles.choose}`}>
                {dataset ? 'Choose another model' : 'Choose a model folder'}
                <input
                  className={styles.picker}
                  type="file"
                  webkitdirectory=""
                  disabled={busy}
                  onChange={choose}
                />
              </label>
              <p className={styles.dataset}>
                {loading
                  ? 'Reading the model…'
                  : dataset
                    ? `${dataset.name}: ${whole(dataset.toolGroups)} tool groups, ${whole(dataset.tools)} tools, ` +
                      `${dataset.products.length} products`
                    : 'No model chosen yet.'}
              </p>
            </div>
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
            <button type="submit" className={`button button-accent ${lab.run}`} disabled={!ready || !dataset || busy}>
              {running ? `Week ${weeks.length} of ${running.weeks}` : 'Run'}
            </button>
            <p className={lab.version} role="status">
              {status}
            </p>
          </div>
        </form>

        <p className={lab.hint} data-intro>
          Download the{' '}
          <a className="link" href={site.smt2020Data}>
            SMT2020 data
          </a>{' '}
          and choose a model folder, such as dataset 1/HVLM_Model/HVLM_Model.asd. It is read on your
          device and never uploaded.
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
              <table className={styles.table}>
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
              <table className={styles.table}>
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
