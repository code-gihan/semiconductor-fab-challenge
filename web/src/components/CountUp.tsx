import { countUp } from '../effects/motion'
import { useAnimeScope } from '../effects/useAnimeScope'

interface CountUpProps {
  value: number
  format: (n: number) => string
}

/**
 * Shows `format(value)`, counting up to it whenever the value changes. The count writes into the
 * text node React rendered, so React and the animation always end on the same text.
 */
export function CountUp({ value, format }: CountUpProps) {
  const ref = useAnimeScope<HTMLSpanElement>(
    ({ root, reduceMotion }) => {
      if (!reduceMotion && root.firstChild instanceof Text) countUp(root.firstChild, value, format)
    },
    [value],
  )
  return <span ref={ref}>{format(value)}</span>
}
