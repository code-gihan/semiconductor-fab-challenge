import lab from '../../../../components/lab/lab.module.css'
import { oneDecimal, percent, twoDecimals, whole } from '../../../../components/lab/format'
import { anchors, site } from '../../../../content/site'
import { riseIn } from '../../../../effects/motion'
import { useAnimeScope } from '../../../../effects/useAnimeScope'
import { type Entry, flows, type Scenario, submission, useLeaderboard } from '../../../../ranking/leaderboard'
import type { Strategy } from '../../../../strategy/strategy'
import styles from './Ranking.module.css'

interface Props {
  /** The strategy in the editor, the one a visitor submits. */
  strategy: Strategy
  /** Opens a ranked strategy in the editor. */
  onOpen: (strategy: Strategy) => void
}

const weeks = (days: number) => whole(days / 7)

const scenarioInWords = ({ dataset, days, warmupDays, seeds, wipLimitLots }: Scenario) =>
  `Every strategy runs ${dataset} for ${weeks(days)} weeks once with each of the seeds ${seeds.join(', ')}; ` +
  `the ${weeks(days - warmupDays)} weeks after a ${weeks(warmupDays)}-week warm-up are scored, and the score is ` +
  `the mean over the runs, ± their standard deviation. ` +
  `The fab keeps flowing while it holds at most ${whole(wipLimitLots)} lots on average, finished or not, ` +
  `1.2 times what the SMT2020 rules hold; strategies over the limit follow, the fewest lots first. ` +
  `The ranking tool scores a strategy file on a computer the same way: see docs/strategy.md.`

const COLUMNS = 8

function EntryRow({ entry, rank, onOpen }: { entry: Entry; rank: number; onOpen: Props['onOpen'] }) {
  return (
    <tr>
      <th scope="row">{rank}</th>
      <td className={styles.text}>
        <a className="link" href={`${site.repository}/issues/${entry.issue}`}>
          {entry.name}
        </a>
      </td>
      <td className={styles.text}>{entry.author}</td>
      <td>
        {twoDecimals(entry.queueTimeViolatedPercent)}% ± {twoDecimals(entry.queueTimeViolatedSd)}
      </td>
      <td>{whole(entry.wipMeanLots)} lots</td>
      <td>{oneDecimal(entry.cycleTimeDays)} days</td>
      <td>{percent(entry.onTimePercent)}</td>
      <td>
        <button type="button" className={styles.open} onClick={() => onOpen(entry.strategy)}>
          Open in the editor
        </button>
      </td>
    </tr>
  )
}

/** The ranking of submitted strategies, read once from the repository, and the way to enter it. */
export function Ranking({ strategy, onOpen }: Props) {
  const { leaderboard, error } = useLeaderboard()
  const flowing = leaderboard?.entries.filter((entry) => flows(leaderboard.scenario, entry)) ?? []
  const clogged = leaderboard?.entries.filter((entry) => !flows(leaderboard.scenario, entry)) ?? []
  const ref = useAnimeScope<HTMLElement>(({ root, reduceMotion }) => {
    if (reduceMotion) return
    riseIn(root, ['h2', '[data-intro]', '[data-panel]'])
  })

  return (
    <section ref={ref} id={anchors.ranking} className={lab.section} aria-labelledby="ranking-title">
      <div className={`${lab.column} ${lab.wide}`}>
        <h2 id="ranking-title">Ranking</h2>
        <p className={lab.intro} data-intro>
          Submit your strategy and a GitHub Action runs it on the ranked scenario. Strategies that keep
          the fab flowing rank first, by fewer queue-time violations, then by the lower mean WIP. Each
          author keeps their best.
        </p>

        <div className={styles.submit} data-panel>
          <a className="button button-accent" href={submission(strategy)} target="_blank" rel="noreferrer">
            Submit {strategy.name || 'your strategy'}
          </a>
          <p>
            Opens a GitHub issue with the strategy in the editor filled in. The Action answers in the
            issue within a few minutes, and the ranking here follows.
          </p>
        </div>

        <div className={styles.board} data-panel>
          {leaderboard ? (
            <>
              <p className={styles.scenario}>{scenarioInWords(leaderboard.scenario)}</p>
              {leaderboard.entries.length > 0 ? (
                <table className={lab.table}>
                  <thead>
                    <tr>
                      <th scope="col">Rank</th>
                      <th scope="col" className={styles.text}>
                        Strategy
                      </th>
                      <th scope="col" className={styles.text}>
                        Author
                      </th>
                      <th scope="col">Queue times violated</th>
                      <th scope="col">Mean WIP</th>
                      <th scope="col">Mean cycle time</th>
                      <th scope="col">On time</th>
                      <th scope="col">
                        <span className="visually-hidden">Open</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {flowing.map((entry, index) => (
                      <EntryRow key={entry.author} entry={entry} rank={index + 1} onOpen={onOpen} />
                    ))}
                  </tbody>
                  {clogged.length > 0 && (
                    <tbody>
                      <tr>
                        <th scope="rowgroup" colSpan={COLUMNS} className={styles.clogged}>
                          Over the WIP limit: the fab clogs
                        </th>
                      </tr>
                      {clogged.map((entry, index) => (
                        <EntryRow key={entry.author} entry={entry} rank={flowing.length + index + 1} onOpen={onOpen} />
                      ))}
                    </tbody>
                  )}
                </table>
              ) : (
                <p>No strategy is ranked yet. Yours can be the first.</p>
              )}
            </>
          ) : (
            <p className={error ? lab.error : undefined} role="status">
              {error ?? 'Reading the ranking…'}
            </p>
          )}
        </div>
      </div>
    </section>
  )
}
