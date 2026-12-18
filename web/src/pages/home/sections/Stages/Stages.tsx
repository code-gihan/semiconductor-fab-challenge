import type { ReactNode } from 'react'
import { DecisionNode, Leaderboard } from '../../../../components/fragments/Fragments'
import { anchors } from '../../../../content/site'
import { photos } from '../../../../content/photos'
import { growUp, riseIn } from '../../../../effects/motion'
import { useAnimeScope } from '../../../../effects/useAnimeScope'
import styles from './Stages.module.css'

interface Stage {
  name: string
  text: string
  tone: 'accent' | 'light' | 'steel'
  picture: ReactNode
}

// Order is carried by size: each stage's tile is larger than the one before.
const stages: Stage[] = [
  {
    name: 'First, draw a rule',
    text: 'Wire measures of a lot through components into a start order. No code, nothing to install.',
    tone: 'accent',
    picture: <DecisionNode />,
  },
  {
    name: 'Then run the fab',
    text: 'SMT2020 production and SMAT2022 transport, simulated in a worker in your browser.',
    tone: 'steel',
    picture: (
      <img
        src={photos.track.src}
        width={photos.track.width}
        height={photos.track.height}
        alt={photos.track.alt}
        loading="lazy"
        decoding="async"
      />
    ),
  },
  {
    name: 'Last, see where it ranks',
    text: 'A fab that keeps flowing first, then fewer queue-time violations, then shorter cycle time.',
    tone: 'light',
    picture: <Leaderboard />,
  },
]

/** How a run goes, from the first block of a rule to its place on the leaderboard. */
export function Stages() {
  const ref = useAnimeScope<HTMLElement>(({ root, reduceMotion }) => {
    if (reduceMotion) return
    riseIn(root, 'h2')
    growUp(root, '[data-tile]')
    riseIn(root, '[data-caption]')
  })

  return (
    <section ref={ref} id={anchors.stages} className={styles.section} aria-labelledby="stages-title">
      <h2 id="stages-title">Draw, run, rank</h2>
      <ol className={styles.stages}>
        {stages.map((stage) => (
          <li key={stage.name} className={styles.stage}>
            <div className={`${styles.tile} ${styles[stage.tone]}`} data-tile>
              {stage.picture}
            </div>
            <div className={styles.caption} data-caption>
              <h3>{stage.name}</h3>
              <p>{stage.text}</p>
            </div>
          </li>
        ))}
      </ol>
    </section>
  )
}
