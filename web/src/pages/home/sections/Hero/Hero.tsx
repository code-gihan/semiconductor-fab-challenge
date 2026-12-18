import type { CSSProperties } from 'react'
import { Frame } from '../../../../components/Frame'
import { anchors, site } from '../../../../content/site'
import { arrive, shutterOpen } from '../../../../effects/motion'
import { useAnimeScope } from '../../../../effects/useAnimeScope'
import { middleTop, stacks } from './heroBoard'
import styles from './Hero.module.css'

const links = [
  { href: `#${anchors.decisions}`, label: 'What you decide' },
  { href: `#${anchors.strategy}`, label: 'Build a strategy' },
  { href: `#${anchors.fab}`, label: 'Run the fab' },
  { href: `#${anchors.ranking}`, label: 'Ranking' },
  { href: `#${anchors.sources}`, label: 'Sources' },
  { href: site.repository, label: 'GitHub' },
]

/** The first screen: a board of fab photographs and facts around one panel that says what this is. */
export function Hero() {
  const ref = useAnimeScope<HTMLElement>(({ reduceMotion }) => {
    if (reduceMotion) return
    shutterOpen('[data-signature]', '[data-signature] img')
    arrive('[data-part]', 20)
    arrive('[data-frame]', 40)
  })

  return (
    <header ref={ref} className={styles.hero}>
      <div className={styles.panel}>
        <nav aria-label="Sections" data-part>
          <ul className={styles.links}>
            {links.map((link) => (
              <li key={link.href}>
                <a className="link" href={link.href}>
                  {link.label}
                </a>
              </li>
            ))}
          </ul>
        </nav>
        <h1 data-part>{site.name}</h1>
        <p className={styles.lead} data-part>
          Write fab dispatching rules as flowcharts, simulate them in your browser, and rank them by
          queue-time violations.
        </p>
        <p className={styles.status} data-part>
          Production runs and is ranked now; OHT transport and its load come next.
        </p>
        <a className={`button button-accent ${styles.action}`} href={`#${anchors.strategy}`} data-part>
          Build a strategy
        </a>
      </div>

      <div className={styles.board}>
        {stacks.map((stack) => (
          <div
            key={stack.area}
            className={styles.stack}
            style={{ gridArea: stack.area, '--offset': `${stack.offset}px` } as CSSProperties}
          >
            {stack.frames.map((frame) => (
              <Frame key={frame.caption} frame={frame} />
            ))}
          </div>
        ))}
        {middleTop.map(({ offset, frame }, i) => (
          <Frame
            key={frame.caption}
            frame={frame}
            className={styles.top}
            style={{ '--col': i + 3, '--offset': `${offset}px` } as CSSProperties}
          />
        ))}
      </div>
    </header>
  )
}
