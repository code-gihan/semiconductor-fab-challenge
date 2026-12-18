import { type ComponentProps, lazy, Suspense } from 'react'
import lab from '../../../../components/lab/lab.module.css'
import { anchors, site } from '../../../../content/site'
import { riseIn } from '../../../../effects/motion'
import { useAnimeScope } from '../../../../effects/useAnimeScope'
import type { StrategyEditor as Editor } from '../../../../strategy/StrategyEditor'

// The editor brings JointJS and the engine that checks strategies: it loads apart from the page,
// which shows first without it, and shows once the engine has loaded.
const StrategyEditor = lazy(async () => {
  const [editor, check] = await Promise.all([import('../../../../strategy/StrategyEditor'), import('../../../../strategy/check')])
  await check.engineLoaded
  return { default: editor.StrategyEditor }
})

/** Where the visitor builds the strategy the fab runs and the ranking scores. */
export function StrategyLab(props: ComponentProps<typeof Editor>) {
  const ref = useAnimeScope<HTMLElement>(({ root, reduceMotion }) => {
    if (reduceMotion) return
    riseIn(root, ['h2', '[data-intro]', '[data-panel]'])
  })

  return (
    <section ref={ref} id={anchors.strategy} className={lab.section} aria-labelledby="strategy-title">
      <div className={`${lab.column} ${lab.wide}`}>
        <h2 id="strategy-title">Build your strategy</h2>
        <p className={lab.intro} data-intro>
          When a tool is free, it starts one of the lots waiting for it. Your strategy picks which: it
          reads each waiting lot and the free tool, works their measures through formulas you write,
          and puts the lots in a start order. The lot first in that order starts.
        </p>
        <div data-panel>
          <Suspense fallback={<p className={lab.hint}>Loading the editor…</p>}>
            <StrategyEditor {...props} />
          </Suspense>
        </div>
        <p className={lab.hint} data-intro>
          Every part and the strategy format are described in{' '}
          <a className="link" href={site.strategyNotes}>
            docs/strategy.md
          </a>
          .
        </p>
      </div>
    </section>
  )
}
