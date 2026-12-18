import { Fragment } from 'react'
import { allPhotos } from '../../content/photos'
import { site } from '../../content/site'
import { growUp, riseIn } from '../../effects/motion'
import { useAnimeScope } from '../../effects/useAnimeScope'
import styles from './SiteFooter.module.css'

/** The name, built from blocks of different heights like tools standing in a bay. */
const HEIGHTS = [100, 74, 88, 66, 96, 80, 70, 100, 84, 62, 92, 76]
const TONES = ['accent', 'light', 'muted'] as const
let blockCount = 0
const wordmark = ['FAB', 'CHALLENGE'].map((word) =>
  [...word].map((letter) => {
    const n = blockCount++
    return { letter, n, tone: TONES[n % TONES.length], height: HEIGHTS[n % HEIGHTS.length] }
  }),
)

const linkGroups = [
  {
    title: 'Project',
    links: [
      { label: 'Repository', href: site.repository },
      { label: 'Port notes', href: site.portNotes },
      { label: 'Issues', href: `${site.repository}/issues` },
    ],
  },
  {
    title: 'Data',
    links: [
      { label: 'SMT2020', href: 'https://p2schedgen.fernuni-hagen.de/index.php/downloads/simulation' },
      { label: 'SMAT2022', href: 'https://github.com/kwoo-lee/smat2022' },
    ],
  },
  {
    title: 'Engine',
    links: [
      { label: 'SharpSim', href: 'https://github.com/kwoo-lee/SharpSim' },
      { label: 'des-engine', href: `${site.repository}/tree/main/crates/des-engine` },
    ],
  },
  {
    title: 'Built with',
    links: [
      { label: 'Rust', href: 'https://www.rust-lang.org/' },
      { label: 'WebAssembly', href: 'https://webassembly.org/' },
      { label: 'React', href: 'https://react.dev/' },
      { label: 'Anime.js', href: 'https://animejs.com/' },
    ],
  },
]

/** The close of every page: the links and photo credits, then the name built large. */
export function SiteFooter() {
  const ref = useAnimeScope<HTMLElement>(({ root, reduceMotion }) => {
    if (reduceMotion) return
    growUp(root, '[data-block]')
    riseIn(root, '[data-group]')
  })

  return (
    <footer ref={ref} className={styles.footer}>
      <div className={styles.columns}>
        <nav className={styles.groups} aria-label="Footer">
          {linkGroups.map((group) => (
            <div key={group.title} data-group>
              <h2>{group.title}</h2>
              <ul>
                {group.links.map((link) => (
                  <li key={link.label}>
                    <a className="link" href={link.href}>
                      {link.label}
                    </a>
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </nav>

        <div className={styles.contact} data-group>
          <p>
            Ideas, questions and bug reports are welcome as{' '}
            <a className="link" href={`${site.repository}/issues`}>
              issues on GitHub
            </a>
            .
          </p>
          <p className={styles.credits}>
            Photographs from Wikimedia Commons:{' '}
            {allPhotos.map(({ credit }, i, all) => (
              <Fragment key={credit.page}>
                <a className="link" href={credit.page}>
                  {credit.title}
                </a>
                {credit.creator ? ` by ${credit.creator}` : ''}, {credit.license}
                {i < all.length - 1 ? '; ' : '.'}
              </Fragment>
            ))}
          </p>
        </div>
      </div>

      <p className={styles.mark} role="img" aria-label={site.name}>
        {wordmark.map((blocks) => (
          <span key={blocks[0].n} className={styles.word}>
            {blocks.map(({ letter, n, tone, height }) => (
              <span
                key={n}
                className={`${styles.block} ${styles[tone]}`}
                style={{ height: `${height}%` }}
                data-block
              >
                {letter}
              </span>
            ))}
          </span>
        ))}
      </p>

      <div className={styles.last}>
        <p>{site.name}, 2026. An open-source project.</p>
        <a className="button button-light" href="#top">
          Back to top
        </a>
      </div>
    </footer>
  )
}
