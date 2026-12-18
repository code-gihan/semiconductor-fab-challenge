import { Decisions } from './sections/Decisions/Decisions'
import { EngineLab } from './sections/EngineLab/EngineLab'
import { FabLab } from './sections/FabLab/FabLab'
import { Hero } from './sections/Hero/Hero'
import { Sources } from './sections/Sources/Sources'
import { Stages } from './sections/Stages/Stages'

/** The landing page; its sections follow the page's argument from what this is to what it rests on. */
export function HomePage() {
  return (
    <>
      <Hero />
      <main>
        <Decisions />
        <Stages />
        <EngineLab />
        <FabLab />
        <Sources />
      </main>
    </>
  )
}
