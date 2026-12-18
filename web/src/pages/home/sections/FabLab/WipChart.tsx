import { type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from 'react'
import { whole } from '../../../../components/lab/format'
import type { FabWeek } from '../../../../engine/fabMessages'
import styles from './FabLab.module.css'

const HEIGHT = 220
const PAD = { top: 12, right: 56, bottom: 28, left: 48 }
const PLOT_HEIGHT = HEIGHT - PAD.top - PAD.bottom

/** The smallest of 1, 2, 2.5 and 5 times a power of ten that is at least `value`. */
function niceCeiling(value: number) {
  const power = 10 ** Math.floor(Math.log10(value))
  return [1, 2, 2.5, 5, 10].map((step) => step * power).find((top) => top >= value) ?? value
}

/** The width of an element, followed as it resizes. */
function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null)
  const [width, setWidth] = useState(0)
  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width))
    if (ref.current) observer.observe(ref.current)
    return () => observer.disconnect()
  }, [])
  return [ref, width] as const
}

interface WipChartProps {
  /** The weeks run so far, the first one week in. */
  weeks: FabWeek[]
  /** Weeks the run lasts: the width of the axis, so the line grows across it as the run goes. */
  span: number
}

/**
 * Lots in the fab at the end of each week. A crosshair reads out the week under the pointer, or
 * the week the arrow keys move to.
 */
export function WipChart({ weeks, span }: WipChartProps) {
  const [plotRef, width] = useWidth<HTMLDivElement>()
  /** The week the crosshair is on, as an index into `weeks`. */
  const [active, setActive] = useState<number>()

  const plotWidth = Math.max(width - PAD.left - PAD.right, 0)
  const top = niceCeiling(Math.max(1, ...weeks.map((week) => week.wip)))
  const x = (index: number) => PAD.left + ((index + 1) / span) * plotWidth
  const y = (wip: number) => PAD.top + (1 - wip / top) * PLOT_HEIGHT
  const toWeek = (index: number) => Math.min(Math.max(index, 0), weeks.length - 1)
  const last = weeks.at(-1)
  const index = active === undefined || !last ? undefined : toWeek(active)
  const shown = index === undefined ? undefined : weeks[index]

  const point = (event: PointerEvent<SVGSVGElement>) => {
    const plotX = event.clientX - event.currentTarget.getBoundingClientRect().left - PAD.left
    setActive(toWeek(Math.round((plotX / plotWidth) * span) - 1))
  }

  const step = (event: KeyboardEvent<SVGSVGElement>) => {
    const moves: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, Home: -Infinity, End: Infinity }
    if (!(event.key in moves)) return
    event.preventDefault()
    setActive((from = weeks.length - 1) => toWeek(from + moves[event.key]))
  }

  return (
    <figure className={styles.chart} data-ui>
      <figcaption className={styles.caption}>Lots in the fab at the end of each week</figcaption>
      <div ref={plotRef} className={styles.plot}>
        <svg
          width={width}
          height={HEIGHT}
          viewBox={`0 0 ${width} ${HEIGHT}`}
          role="img"
          aria-label={
            last
              ? `Lots in the fab: ${whole(last.wip)} after week ${weeks.length} of ${span}`
              : 'Lots in the fab: no weeks run yet'
          }
          tabIndex={last ? 0 : -1}
          onPointerMove={point}
          onPointerLeave={() => setActive(undefined)}
          onFocus={() => setActive(weeks.length - 1)}
          onBlur={() => setActive(undefined)}
          onKeyDown={step}
        >
          {[0, top / 2, top].map((tick) => (
            <g key={tick} className={styles.grid}>
              <line x1={PAD.left} x2={PAD.left + plotWidth} y1={y(tick)} y2={y(tick)} />
              {last && (
                <text x={PAD.left - 8} y={y(tick)} textAnchor="end" dominantBaseline="middle">
                  {whole(tick)}
                </text>
              )}
            </g>
          ))}
          {!last && (
            <text
              className={styles.empty}
              x={PAD.left + plotWidth / 2}
              y={PAD.top + PLOT_HEIGHT / 2}
              textAnchor="middle"
              dominantBaseline="middle"
            >
              Each week appears here as it is simulated
            </text>
          )}
          <g className={styles.axis}>
            <text x={PAD.left} y={HEIGHT - 6}>
              Start
            </text>
            <text x={PAD.left + plotWidth} y={HEIGHT - 6} textAnchor="end">
              Week {span}
            </text>
          </g>
          {index !== undefined && (
            <line className={styles.crosshair} x1={x(index)} x2={x(index)} y1={PAD.top} y2={PAD.top + PLOT_HEIGHT} />
          )}
          <polyline className={styles.line} points={weeks.map((week, i) => `${x(i)},${y(week.wip)}`).join(' ')} />
          {last && (
            <>
              <circle className={styles.end} cx={x(weeks.length - 1)} cy={y(last.wip)} r={4} />
              <text className={styles.endLabel} x={x(weeks.length - 1) + 10} y={y(last.wip)} dominantBaseline="middle">
                {whole(last.wip)}
              </text>
            </>
          )}
        </svg>
        {shown && index !== undefined && (
          <div
            className={styles.tooltip}
            style={{ left: x(index) }}
            data-flip={(index + 1) / span > 0.5 || undefined}
          >
            <strong>{whole(shown.wip)} lots in the fab</strong>
            <span>{whole(shown.completed)} completed so far</span>
            <span>
              Week {index + 1}, day {whole(shown.day)}
            </span>
          </div>
        )}
      </div>
    </figure>
  )
}
