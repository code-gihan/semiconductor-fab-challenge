import { type KeyboardEvent, useState } from 'react'
import { anchors, site } from '../../../../content/site'
import { sources } from '../../../../content/sources'
import { riseIn } from '../../../../effects/motion'
import { useAnimeScope } from '../../../../effects/useAnimeScope'
import styles from './Sources.module.css'

const tabId = (i: number) => `source-tab-${i}`
const panelId = (i: number) => `source-panel-${i}`

/** The research and code the challenge is built on, one tab per source. */
export function Sources() {
  const [active, setActive] = useState(0)
  const source = sources[active]

  const ref = useAnimeScope<HTMLElement>(({ root, reduceMotion }) => {
    if (reduceMotion) return
    riseIn(root, ['h2', '[data-action]', '[role="tab"]'])
  })
  // Runs again for every tab, so a new tab's rows rise into place.
  const listRef = useAnimeScope<HTMLUListElement>(
    ({ root, reduceMotion }) => {
      if (!reduceMotion) riseIn(root, '[data-band]', 16)
    },
    [active],
  )

  // Arrow keys, Home and End move between tabs, as in any tab list.
  const onTabKey = (event: KeyboardEvent) => {
    const last = sources.length - 1
    const next = {
      ArrowRight: active === last ? 0 : active + 1,
      ArrowDown: active === last ? 0 : active + 1,
      ArrowLeft: active === 0 ? last : active - 1,
      ArrowUp: active === 0 ? last : active - 1,
      Home: 0,
      End: last,
    }[event.key]
    if (next === undefined) return
    event.preventDefault()
    setActive(next)
    document.getElementById(tabId(next))?.focus()
  }

  return (
    <section ref={ref} id={anchors.sources} className={styles.section} aria-labelledby="sources-title">
      <div className={styles.head}>
        <h2 id="sources-title">
          <span className={styles.soft}>Open research,</span> open code
        </h2>
        <a className="button button-light" href={site.repository} data-action>
          Open the repository
        </a>
      </div>

      <div className={styles.body}>
        <div className={styles.tabs} role="tablist" aria-label="Sources">
          {sources.map((s, i) => (
            <button
              key={s.name}
              id={tabId(i)}
              type="button"
              role="tab"
              aria-selected={i === active}
              aria-controls={panelId(i)}
              tabIndex={i === active ? 0 : -1}
              className={styles.tab}
              onClick={() => setActive(i)}
              onKeyDown={onTabKey}
            >
              <span>{s.name}</span>
              <span>{s.year}</span>
            </button>
          ))}
        </div>

        <div id={panelId(active)} role="tabpanel" aria-labelledby={tabId(active)} className={styles.panel}>
          <ul ref={listRef} className={styles.bands}>
            {source.items.map((item) => (
              <li key={item.title} className={styles.band} data-band>
                <span className={styles.key}>{item.key}</span>
                <span className={styles.what}>
                  {item.href ? (
                    <a className="link" href={item.href}>
                      {item.title}
                    </a>
                  ) : (
                    item.title
                  )}
                  <span className={styles.note}>{item.note}</span>
                </span>
                {item.people && <span className={styles.people}>{item.people}</span>}
              </li>
            ))}
          </ul>
        </div>
      </div>
    </section>
  )
}
