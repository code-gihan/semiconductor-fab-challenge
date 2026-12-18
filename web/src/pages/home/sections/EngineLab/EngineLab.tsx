import { type FormEvent, useState } from 'react'
import { CountUp } from '../../../../components/CountUp'
import { anchors, site } from '../../../../content/site'
import { fillBar, riseIn } from '../../../../effects/motion'
import { useAnimeScope } from '../../../../effects/useAnimeScope'
import { EVENT_LISTS, type EventListName, type RunResult } from '../../../../engine/messages'
import { useSimulationWorker } from '../../../../engine/useSimulationWorker'
import styles from './EngineLab.module.css'

const HOLD_OPTIONS = [100, 1_000, 10_000]
const END_OPTIONS = [100, 1_000]

const LIST_LABELS: Record<EventListName, string> = {
  EventList: 'Sorted list',
  MListEventList: 'MList',
  MultiTierMListEventList: 'Multi-tier MList',
}

const whole = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 })
const oneDecimal = new Intl.NumberFormat('en-US', { maximumFractionDigits: 1 })
const millions = (n: number) => `${oneDecimal.format(n / 1e6)} M`

const eventsPerSecond = (r: RunResult) => r.executedEvents / Math.max(r.elapsedMs / 1_000, 1e-6)

/**
 * The live part of the page: the real engine, compiled to WebAssembly, runs the hold model in a
 * worker. Each event list's latest throughput with the same settings is compared side by side.
 */
export function EngineLab() {
  const { engineVersion, running, result, comparison, error, run } = useSimulationWorker()
  const [eventList, setEventList] = useState<EventListName>('MListEventList')
  const [hold, setHold] = useState(1_000)
  const [endSeconds, setEndSeconds] = useState(1_000)
  const [seed, setSeed] = useState(1)

  const compared = comparison.filter(
    (r) => r.request.hold === hold && r.request.endSeconds === endSeconds && r.request.seed === seed,
  )
  const fastest = Math.max(1, ...compared.map(eventsPerSecond))

  const ref = useAnimeScope<HTMLElement>(({ root, reduceMotion }) => {
    if (reduceMotion) return
    riseIn(root, ['h2', '[data-intro]', '[data-panel]'])
  })
  const barsRef = useAnimeScope<HTMLUListElement>(
    ({ reduceMotion }) => {
      if (!reduceMotion) fillBar('[data-bar]')
    },
    [result],
  )

  const submit = (event: FormEvent) => {
    event.preventDefault()
    run({ eventList, hold, endSeconds, seed })
  }

  return (
    <section ref={ref} id={anchors.engine} className={styles.section} aria-labelledby="engine-title">
      <div className={styles.column}>
        <h2 id="engine-title">Run the engine</h2>
        <p className={styles.intro} data-intro>
          des-engine is this project’s Rust port of SharpSim, compiled to WebAssembly. Here it runs
          the hold model, the classic benchmark for pending-event sets, in a background worker.
        </p>

        <div className={styles.panel} data-panel>
          <div className={styles.demo} aria-live="polite">
            <div className={styles.headline}>
              <strong>{result ? <CountUp value={eventsPerSecond(result)} format={millions} /> : '–'}</strong>
              <span className={styles.unit}>events per second</span>
            </div>
            <dl className={styles.figures}>
              <div>
                <dt>Executed events</dt>
                <dd>{result ? <CountUp value={result.executedEvents} format={whole.format} /> : '–'}</dd>
              </div>
              <div>
                <dt>Simulated time</dt>
                <dd>{result ? `${whole.format(result.endTime)} s` : '–'}</dd>
              </div>
              <div>
                <dt>Wall-clock time</dt>
                <dd>{result ? `${oneDecimal.format(result.elapsedMs)} ms` : '–'}</dd>
              </div>
            </dl>
            <ul ref={barsRef} className={styles.bars} aria-label="Throughput of each event list with these settings">
              {EVENT_LISTS.map((name) => {
                const measured = compared.find((r) => r.request.eventList === name)
                return (
                  <li key={name}>
                    <span>{LIST_LABELS[name]}</span>
                    <span className={styles.track}>
                      {measured && (
                        <span
                          className={styles.fill}
                          style={{ width: `${(eventsPerSecond(measured) / fastest) * 100}%` }}
                          data-bar
                        />
                      )}
                    </span>
                    <span className={styles.value}>
                      {measured ? millions(eventsPerSecond(measured)) : 'not run'}
                    </span>
                  </li>
                )
              })}
            </ul>
            <a className={`link ${styles.notes}`} href={site.portNotes}>
              How the port maps to SharpSim
            </a>
          </div>

          <form className={styles.controls} onSubmit={submit}>
            <label className={styles.control}>
              <span>Event list</span>
              <select value={eventList} onChange={(e) => setEventList(e.target.value as EventListName)}>
                {EVENT_LISTS.map((name) => (
                  <option key={name} value={name}>
                    {LIST_LABELS[name]}
                  </option>
                ))}
              </select>
            </label>
            <label className={styles.control}>
              <span>Events in flight</span>
              <select value={hold} onChange={(e) => setHold(Number(e.target.value))}>
                {HOLD_OPTIONS.map((n) => (
                  <option key={n} value={n}>
                    {whole.format(n)}
                  </option>
                ))}
              </select>
            </label>
            <label className={styles.control}>
              <span>Simulated seconds</span>
              <select value={endSeconds} onChange={(e) => setEndSeconds(Number(e.target.value))}>
                {END_OPTIONS.map((n) => (
                  <option key={n} value={n}>
                    {whole.format(n)}
                  </option>
                ))}
              </select>
            </label>
            <label className={styles.control}>
              <span>Seed</span>
              <input
                type="number"
                min={1}
                max={9_999}
                value={seed}
                onChange={(e) => setSeed(Math.max(1, Math.trunc(e.target.valueAsNumber) || 1))}
              />
            </label>
            <button type="submit" className={`button button-accent ${styles.run}`} disabled={!engineVersion || running}>
              {running ? 'Running…' : engineVersion ? 'Run' : 'Loading engine…'}
            </button>
            <p className={styles.version}>
              {engineVersion ? `des-engine ${engineVersion}, WebAssembly` : 'Loading the engine…'}
            </p>
          </form>
        </div>

        <p className={styles.hint} data-intro>
          Run each event list with the same settings to compare them. Everything is computed on
          your device.
        </p>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </section>
  )
}
