import type { ComponentType } from 'react'
import {
  LotQueue,
  OhtVehicles,
  QueueTimeWindow,
  RankKeys,
  RuleFlow,
  SetupChoice,
} from '../../../../components/fragments/Fragments'
import { anchors } from '../../../../content/site'
import { riseIn, slideIn } from '../../../../effects/motion'
import { useAnimeScope } from '../../../../effects/useAnimeScope'
import styles from './Decisions.module.css'

interface Decision {
  title: string
  text: string
  Fragment: ComponentType
}

// Read in rows of three: the text leads in the first, third and fifth cells, the fragment in the
// others, so the fragments form a checkerboard.
const decisions: Decision[] = [
  {
    title: 'Equipment dispatching',
    text: 'When a tool comes free, your rule picks which waiting lot it runs next.',
    Fragment: LotQueue,
  },
  {
    title: 'Setups',
    text: 'Decide when a tool switches recipe, and which family of lots follows the change.',
    Fragment: SetupChoice,
  },
  {
    title: 'OHT dispatching',
    text: 'Choose which overhead vehicle fetches a waiting FOUP, and which FOUP waits for the next one.',
    Fragment: OhtVehicles,
  },
  {
    title: 'Queue-time windows',
    text: 'Some steps must follow others within a time limit. Every lot that misses one counts against you.',
    Fragment: QueueTimeWindow,
  },
  {
    title: 'Flowcharts, not code',
    text: 'Build each rule from conditions and sorts joined by arrows, on a canvas in the page.',
    Fragment: RuleFlow,
  },
  {
    title: 'Two scores',
    text: 'A strategy has to keep the fab flowing. Then it is ranked by queue-time violations, then by mean cycle time.',
    Fragment: RankKeys,
  },
]

/** The decisions a player writes rules for, each beside the piece of the tool where it is made. */
export function Decisions() {
  const ref = useAnimeScope<HTMLElement>(({ root, reduceMotion }) => {
    if (reduceMotion) return
    riseIn(root, ['h2', '[data-cell]'])
    slideIn(root, '[data-fragment]', 48)
  })

  return (
    <section ref={ref} id={anchors.decisions} className={styles.section} aria-labelledby="decisions-title">
      <h2 id="decisions-title">What you decide</h2>
      <div className={styles.grid}>
        {decisions.map(({ title, text, Fragment }) => (
          <article key={title} className={styles.cell} data-cell>
            <div className={styles.text}>
              <h3>{title}</h3>
              <p>{text}</p>
            </div>
            <div className={styles.fragment} data-fragment>
              <Fragment />
            </div>
          </article>
        ))}
      </div>
    </section>
  )
}
