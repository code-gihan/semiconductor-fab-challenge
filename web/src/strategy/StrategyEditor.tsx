// The strategy editor: one canvas between the measures and the start order. Formulas are written in
// place, `name = formula`; the engine checks every change before the editor takes it.
import {
  type ClipboardEvent,
  type Dispatch,
  type KeyboardEvent,
  type SetStateAction,
  useCallback,
  useEffect,
  useRef,
  useState,
} from 'react'
import { createCanvas } from './canvas'
import { refusal } from './check'
import { freePosition, positioned } from './layout'
import { FORMULA_HELP } from './parts'
import {
  addComponent,
  defineComponent,
  definitionOf,
  freeName,
  readDefinition,
  readersOf,
  removeComponent,
  type Strategy,
} from './strategy'
import styles from './StrategyEditor.module.css'
import { StrategyJson } from './StrategyJson'
import { TEMPLATES } from './templates'

/** A formula being written: formula `id`, or a new one at `at`, in the drawing's coordinates. */
interface Writing {
  id?: string
  at: [number, number]
  /** Where the field goes, in pixels from the drawing's top left corner. */
  position: { x: number; y: number }
  text: string
  problem?: string
}

interface Props {
  strategy: Strategy
  /** A state setter: the editor passes it updates as functions too. */
  onChange: Dispatch<SetStateAction<Strategy>>
  history: { undo: () => void; redo: () => void; canUndo: boolean; canRedo: boolean }
}

export function StrategyEditor({ strategy, onChange, history }: Props) {
  const [chosen, setChosen] = useState<string>()
  const [writing, setWriting] = useState<Writing>()
  const [notice, setNotice] = useState<string>()
  // A formula that is gone, as when a template replaces the strategy, is no longer chosen.
  const selected = strategy.nodes.some(({ id }) => id === chosen) ? chosen : undefined

  const board = useRef<HTMLDivElement>(null)
  const container = useRef<HTMLDivElement>(null)
  const field = useRef<HTMLTextAreaElement>(null)
  const canvas = useRef<ReturnType<typeof createCanvas>>(null)
  // The strategy the canvas edits, read when an edit is made.
  const latest = useRef(strategy)
  useEffect(() => {
    latest.current = strategy
  }, [strategy])

  /** Chooses formula `id`, or none, with the focus on the canvas for the shortcuts. */
  const select = useCallback((id: string | undefined) => {
    setChosen(id)
    setNotice(undefined)
    board.current?.focus({ preventScroll: true })
  }, [])

  useEffect(() => {
    const element = container.current
    if (!element) return
    const created = createCanvas(element, {
      // An edit on the canvas is taken if the engine takes the strategy with it, else it says why not.
      edit: (change) => {
        const next = change(latest.current)
        const problem = refusal(next)
        setNotice(problem)
        if (!problem) onChange(next)
      },
      select,
      open: (formula) =>
        setWriting(
          'id' in formula
            ? { ...formula, position: created.pixel(formula.at), text: definitionOf(formula) }
            : { at: formula.at, position: created.pixel(formula.at), text: '' },
        ),
      // While a formula is written, a name pointed at goes in at the cursor.
      pick: (name) => {
        const text = field.current
        if (!text) return false
        text.setRangeText(name, text.selectionStart, text.selectionEnd, 'end')
        setWriting((current) => current && { ...current, text: text.value, problem: undefined })
        return true
      },
    })
    canvas.current = created
    return () => {
      canvas.current = null
      created.remove()
    }
  }, [onChange, select])

  // With `onChange` among them, a canvas made again shows the strategy at once.
  useEffect(() => {
    canvas.current?.show(strategy, selected)
  }, [strategy, selected, onChange])

  /** Opens formula `id`, or a new one, for writing. */
  const write = (id?: string) => {
    const shown = canvas.current
    if (!shown) return
    const formula = positioned(strategy).nodes.find((component) => component.id === id)
    const at = formula?.at ?? freePosition(strategy)
    setWriting({ id: formula?.id, at, position: shown.pixel(at), text: formula ? definitionOf(formula) : '' })
  }

  /** Takes the formula written, if the engine takes the strategy with it. */
  const keep = (current: Writing) => {
    const { name, formula } = readDefinition(current.text)
    const old = strategy.nodes.find(({ id }) => id === current.id)
    const id = name ?? old?.id ?? freeName(strategy, 'f')
    const next = old ? defineComponent(strategy, old.id, id, formula) : addComponent(strategy, { id, formula, at: current.at })
    const problem = refusal(next)
    if (problem) {
      setWriting({ ...current, problem })
      return
    }
    if (old?.id !== id || old.formula !== formula) onChange(next)
    setWriting(undefined)
    select(id)
  }

  const remove = (id: string) => {
    const readers = readersOf(strategy, id)
    if (readers.length > 0) {
      setNotice(`${readers.join(', ')} ${readers.length === 1 ? 'reads' : 'read'} ${id}: change ${readers.length === 1 ? 'it' : 'them'} first.`)
      return
    }
    onChange(removeComponent(strategy, id))
    select(undefined)
  }

  // Shortcuts while the canvas has the focus, not while a formula is written.
  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.target !== event.currentTarget) return
    const command = event.ctrlKey || event.metaKey
    const key = event.key.toLowerCase()
    if (command && (key === 'y' || (key === 'z' && event.shiftKey))) history.redo()
    else if (command && key === 'z') history.undo()
    else if (selected && (key === 'delete' || key === 'backspace')) remove(selected)
    else if (selected && (key === 'enter' || key === 'f2')) write(selected)
    else if (key === 'escape') select(undefined)
    else return
    event.preventDefault()
  }

  const copy = (event: ClipboardEvent<HTMLDivElement>) => {
    const formula = strategy.nodes.find(({ id }) => id === selected)
    if (event.target !== event.currentTarget || !formula) return
    event.clipboardData.setData('text/plain', definitionOf(formula))
    event.preventDefault()
  }

  // A formula pasted comes in under a name of its own.
  const paste = (event: ClipboardEvent<HTMLDivElement>) => {
    if (event.target !== event.currentTarget) return
    event.preventDefault()
    const { name, formula } = readDefinition(event.clipboardData.getData('text/plain'))
    const id = freeName(strategy, name ?? 'f')
    const next = addComponent(strategy, { id, formula, at: freePosition(strategy) })
    const problem = refusal(next)
    if (problem) {
      setNotice(`What was pasted is no formula: ${problem}`)
      return
    }
    onChange(next)
    select(id)
  }

  const fieldKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>, current: Writing) => {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault()
      keep(current)
    } else if (event.key === 'Escape') {
      event.preventDefault()
      setWriting(undefined)
      board.current?.focus({ preventScroll: true })
    }
  }

  return (
    <div className={styles.editor}>
      <div className={styles.toolbar}>
        <label className={styles.name}>
          <span>Start from</span>
          <select
            value=""
            onChange={(event) => {
              onChange(TEMPLATES[Number(event.target.value)])
              setWriting(undefined)
            }}
          >
            <option value="" disabled>
              A template…
            </option>
            {TEMPLATES.map((template, index) => (
              <option key={template.name} value={index}>
                {template.name}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.name}>
          <span>Name</span>
          <input
            value={strategy.name ?? ''}
            maxLength={60}
            placeholder="Unnamed"
            onChange={(event) => onChange((current) => ({ ...current, name: event.target.value }))}
          />
        </label>
        <div className={styles.actions}>
          <button type="button" className={styles.tool} onClick={() => write()}>
            Add formula
          </button>
          <button type="button" className={styles.tool} disabled={!history.canUndo} title="Ctrl+Z" onClick={history.undo}>
            Undo
          </button>
          <button
            type="button"
            className={styles.tool}
            disabled={!history.canRedo}
            title="Ctrl+Shift+Z"
            onClick={history.redo}
          >
            Redo
          </button>
        </div>
      </div>

      <div className={styles.board}>
        <div
          ref={board}
          className={styles.canvas}
          tabIndex={0}
          aria-label="Strategy canvas"
          onKeyDown={keyDown}
          onCopy={copy}
          onPaste={paste}
          data-ui
        >
          <div ref={container} />
          {writing && (
            <div className={styles.writing} style={{ left: writing.position.x, top: writing.position.y }}>
              <textarea
                ref={field}
                aria-label="Formula"
                aria-invalid={writing.problem !== undefined}
                aria-describedby="formula-help"
                autoFocus
                spellCheck={false}
                rows={3}
                value={writing.text}
                placeholder={`${freeName(strategy, 'f')} = due_hours / work_left_hours`}
                onChange={(event) => {
                  const text = event.target.value
                  setWriting((current) => current && { ...current, text, problem: undefined })
                }}
                onKeyDown={(event) => fieldKeyDown(event, writing)}
              />
              <p id="formula-help" className={writing.problem ? styles.problem : styles.hint} role={writing.problem ? 'alert' : undefined}>
                {writing.problem ?? `${FORMULA_HELP}. Click a measure or a formula to put its name in. Enter keeps it, Esc lets it go.`}
              </p>
            </div>
          )}
        </div>
        {notice ? (
          <p className={styles.problem} role="alert">
            {notice}
          </p>
        ) : (
          <p className={styles.hint}>
            Double-click the canvas to write a formula, or a formula to change it. Drag a name to the start
            order to sort by it, and click a key to turn its order; drag one to Hold to keep lots waiting
            while it is not 0. Delete removes a formula, Ctrl+Z undoes, Ctrl+C and Ctrl+V copy a formula.
          </p>
        )}
      </div>
      <StrategyJson strategy={strategy} onChange={onChange} />
    </div>
  )
}
