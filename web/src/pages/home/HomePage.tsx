import { anchors } from '../../content/site'
import { useHistory } from '../../strategy/history'
import { positioned } from '../../strategy/layout'
import type { Strategy } from '../../strategy/strategy'
import { FIRST_STRATEGY } from '../../strategy/templates'
import { Decisions } from './sections/Decisions/Decisions'
import { EngineLab } from './sections/EngineLab/EngineLab'
import { FabLab } from './sections/FabLab/FabLab'
import { Hero } from './sections/Hero/Hero'
import { Ranking } from './sections/Ranking/Ranking'
import { Sources } from './sections/Sources/Sources'
import { Stages } from './sections/Stages/Stages'
import { StrategyLab } from './sections/StrategyLab/StrategyLab'

/**
 * The landing page; its sections follow the page's argument from what this is to what it rests on.
 * The strategy is built in one section, run in the next and submitted in the ranking.
 */
export function HomePage() {
  const { value: strategy, set: setStrategy, ...history } = useHistory<Strategy>(FIRST_STRATEGY)

  const open = (ranked: Strategy) => {
    setStrategy(positioned(ranked))
    document.getElementById(anchors.strategy)?.scrollIntoView()
  }

  return (
    <>
      <Hero />
      <main>
        <Decisions />
        <Stages />
        <StrategyLab strategy={strategy} onChange={setStrategy} history={history} />
        <FabLab strategy={strategy} />
        <Ranking strategy={strategy} onOpen={open} />
        <EngineLab />
        <Sources />
      </main>
    </>
  )
}
