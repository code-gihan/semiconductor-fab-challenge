// The strategy editor: start from a template, add components, wire them on the canvas between the
// inputs and the start order, set each part in the inspector, and keep or open strategies as JSON.
import { type Dispatch, type SetStateAction, useEffect, useRef, useState } from 'react'
import { createCanvas, type Selection } from './canvas'
import { Inspector } from './Inspector'
import { freePosition } from './layout'
import { OPERATIONS } from './parts'
import { addComponent, MAX_COMPONENTS, type Operation, type Strategy } from './strategy'
import styles from './StrategyEditor.module.css'
import { StrategyJson } from './StrategyJson'
import { TEMPLATES } from './templates'

const OPERATION_LIST = Object.keys(OPERATIONS) as Operation[]
const OUTPUT: Selection = { kind: 'output' }

interface Props {
  strategy: Strategy
  /** A state setter: the editor passes it updates as functions too. */
  onChange: Dispatch<SetStateAction<Strategy>>
}

export function StrategyEditor({ strategy, onChange }: Props) {
  const [chosen, setChosen] = useState<Selection>(OUTPUT)
  // A component that is gone, as when a template replaces the strategy, leaves the output selected.
  const selection =
    chosen.kind === 'component' && !strategy.nodes.some(({ id }) => id === chosen.id) ? OUTPUT : chosen

  const container = useRef<HTMLDivElement>(null)
  const canvas = useRef<ReturnType<typeof createCanvas>>(null)

  useEffect(() => {
    const element = container.current
    if (!element) return
    const created = createCanvas(element, { edit: onChange, select: setChosen })
    canvas.current = created
    return () => {
      canvas.current = null
      created.remove()
    }
  }, [onChange])

  // With `onChange` among them, a canvas made again shows the strategy at once.
  useEffect(() => {
    canvas.current?.show(strategy, selection)
  }, [strategy, selection, onChange])

  const add = (op: Operation) => {
    const added = addComponent(strategy, op, freePosition(strategy))
    onChange(added.strategy)
    setChosen({ kind: 'component', id: added.id })
  }

  return (
    <div className={styles.editor}>
      <div className={styles.toolbar}>
        <div className={styles.group} role="group" aria-labelledby="strategy-templates">
          <span id="strategy-templates">Start from</span>
          {TEMPLATES.map((template) => (
            <button key={template.name} type="button" className={styles.tool} onClick={() => onChange(template)}>
              {template.name}
            </button>
          ))}
        </div>
        <label className={styles.name}>
          <span>Name</span>
          <input
            value={strategy.name ?? ''}
            maxLength={60}
            placeholder="Unnamed"
            onChange={(event) => onChange((current) => ({ ...current, name: event.target.value }))}
          />
        </label>
      </div>

      <div className={styles.group} role="group" aria-labelledby="strategy-add">
        <span id="strategy-add">Add</span>
        {OPERATION_LIST.map((op) => (
          <button
            key={op}
            type="button"
            className={styles.tool}
            disabled={strategy.nodes.length >= MAX_COMPONENTS}
            title={OPERATIONS[op].description}
            onClick={() => add(op)}
          >
            {OPERATIONS[op].label}
          </button>
        ))}
      </div>

      <div className={styles.workspace}>
        <div className={styles.board}>
          <div ref={container} className={styles.canvas} data-ui />
          <p className={styles.hint}>
            Drag from a dot on the right of a part to a dot on the left of another, and point at a wire to cut
            it. Drag a part lower or further right and the drawing grows.
          </p>
        </div>
        <Inspector strategy={strategy} selection={selection} onChange={onChange} onSelect={setChosen} />
      </div>
      <StrategyJson strategy={strategy} onChange={onChange} />
    </div>
  )
}
