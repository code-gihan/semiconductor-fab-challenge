// The inspector: the part of the strategy selected on the canvas, set with ordinary controls.
// Everything the canvas does can be done here too, from the keyboard.
import { type Dispatch, type SetStateAction, useState } from 'react'
import { operationTitle, type Selection, selectionKey, selectionOf } from './canvas'
import { COMPARISONS, MEASURES, OPERATIONS, ORDER } from './parts'
import {
  type Comparison,
  type Component,
  connect,
  disconnect,
  MAX_KEYS,
  type Measure,
  reads,
  removeComponent,
  renameComponent,
  setComparison,
  type Source,
  type Strategy,
} from './strategy'
import styles from './StrategyEditor.module.css'

type Edit = Dispatch<SetStateAction<Strategy>>

const MEASURE_LIST = Object.keys(MEASURES) as Measure[]
const COMPARISON_LIST = Object.keys(COMPARISONS) as Comparison[]
const NAME_LENGTH = 16

interface Props {
  strategy: Strategy
  selection: Selection
  onChange: Edit
  onSelect: (selection: Selection) => void
}

export function Inspector({ strategy, selection, onChange, onSelect }: Props) {
  const component = selection.kind === 'component' && strategy.nodes.find(({ id }) => id === selection.id)
  return (
    <div className={styles.inspector}>
      <label className={styles.field}>
        <span>Part</span>
        <select value={selectionKey(selection)} onChange={(event) => onSelect(selectionOf(event.target.value))}>
          <option value="input">Waiting lot (input)</option>
          {strategy.nodes.map((node) => (
            <option key={node.id} value={selectionKey({ kind: 'component', id: node.id })}>
              {node.id}: {operationTitle(node)}
            </option>
          ))}
          <option value="output">Start order (output)</option>
        </select>
      </label>
      {component ? (
        <ComponentPart strategy={strategy} component={component} onChange={onChange} onSelect={onSelect} />
      ) : selection.kind === 'input' ? (
        <InputPart />
      ) : (
        <OutputPart strategy={strategy} onChange={onChange} />
      )}
    </div>
  )
}

function InputPart() {
  return (
    <>
      <h3>Waiting lot</h3>
      <p>What the strategy reads about each lot waiting at a tool group when one of its tools is free.</p>
      <dl className={styles.measures}>
        {MEASURE_LIST.map((measure) => (
          <div key={measure}>
            <dt>{MEASURES[measure].label}</dt>
            <dd>{MEASURES[measure].description}</dd>
          </div>
        ))}
      </dl>
    </>
  )
}

function OutputPart({ strategy, onChange }: { strategy: Strategy; onChange: Edit }) {
  return (
    <>
      <h3>Start order</h3>
      <p>{strategy.keys.length > 0 ? ORDER.description : ORDER.empty}</p>
      <ul className={styles.rows}>
        {strategy.keys.map((key, index) => (
          <li key={index}>
            <span>{ORDER.key(index)}</span>
            <SourceSelect
              strategy={strategy}
              source={key}
              label={ORDER.key(index)}
              onChange={(source) => onChange((current) => connect(current, source, { key: index }))}
            />
            <button
              type="button"
              className={styles.quiet}
              onClick={() => onChange((current) => disconnect(current, { key: index }))}
            >
              Remove
            </button>
          </li>
        ))}
      </ul>
      <button
        type="button"
        className={styles.tool}
        disabled={strategy.keys.length >= MAX_KEYS}
        onClick={() => onChange((current) => connect(current, { lot: 'priority' }, { key: current.keys.length }))}
      >
        Add a key
      </button>
    </>
  )
}

interface ComponentProps {
  strategy: Strategy
  component: Component
  onChange: Edit
  onSelect: (selection: Selection) => void
}

function ComponentPart({ strategy, component, onChange, onSelect }: ComponentProps) {
  const { id, op } = component
  // A component may read any other that does not read it, or it would read its own result.
  const readable = (other: string) => other !== id && !reads(strategy, other, id)
  const rename = (name: string) => {
    onChange((current) => renameComponent(current, id, name))
    onSelect({ kind: 'component', id: name })
  }
  return (
    <>
      <h3>{operationTitle(component)}</h3>
      <p>{OPERATIONS[op].description}</p>
      <NameField
        name={id}
        taken={strategy.nodes.map((node) => node.id)}
        onRename={rename}
      />
      {op === 'if' && (
        <label className={styles.field}>
          <span>Compare</span>
          <select
            value={component.compare}
            onChange={(event) => onChange((current) => setComparison(current, id, event.target.value as Comparison))}
          >
            {COMPARISON_LIST.map((comparison) => (
              <option key={comparison} value={comparison}>
                A {COMPARISONS[comparison]} B
              </option>
            ))}
          </select>
        </label>
      )}
      <ul className={styles.rows}>
        {OPERATIONS[op].inputs.map(({ name, value: number }, input) => {
          const source = component.in[input]
          const target = { component: id, input }
          const set = (next: Source) => onChange((current) => connect(current, next, target))
          return (
            <li key={name}>
              <span>{name}</span>
              <SourceSelect strategy={strategy} source={source} label={name} readable={readable} number={number} onChange={set} />
              {'value' in source && <NumberField value={source.value} label={`${name}, a number`} onChange={(value) => set({ value })} />}
            </li>
          )
        })}
      </ul>
      <button
        type="button"
        className={styles.tool}
        onClick={() => {
          onChange((current) => removeComponent(current, id))
          onSelect({ kind: 'output' })
        }}
      >
        Delete {id}
      </button>
    </>
  )
}

interface SourceSelectProps {
  strategy: Strategy
  source: Source
  label: string
  /** Which components may be read; all by default. */
  readable?: (id: string) => boolean
  /** The number a fixed number starts at; without it, no number can be chosen. */
  number?: number
  onChange: (source: Source) => void
}

/** Where an input or a key takes its value from: a measure, a component or a number. */
function SourceSelect({ strategy, source, label, readable = () => true, number, onChange }: SourceSelectProps) {
  const value = 'lot' in source ? `lot:${source.lot}` : 'node' in source ? `node:${source.node}` : 'value'
  const components = strategy.nodes.filter(({ id }) => readable(id))
  const choose = (choice: string) => {
    const [kind, name] = choice.split(/:(.*)/)
    onChange(kind === 'lot' ? { lot: name as Measure } : kind === 'node' ? { node: name } : { value: number ?? 0 })
  }
  return (
    <select aria-label={label} value={value} onChange={(event) => choose(event.target.value)}>
      {number !== undefined && <option value="value">A number</option>}
      <optgroup label="Waiting lot">
        {MEASURE_LIST.map((measure) => (
          <option key={measure} value={`lot:${measure}`}>
            {MEASURES[measure].label}
          </option>
        ))}
      </optgroup>
      {components.length > 0 && (
        <optgroup label="Components">
          {components.map((component) => (
            <option key={component.id} value={`node:${component.id}`}>
              {component.id}: {operationTitle(component)}
            </option>
          ))}
        </optgroup>
      )}
    </select>
  )
}

/**
 * A number typed freely: what is typed stays while it is not a number yet ("-", "1e"), and a
 * number set from elsewhere replaces it.
 */
function NumberField({ value, label, onChange }: { value: number; label: string; onChange: (value: number) => void }) {
  const [typed, setTyped] = useState({ value, text: String(value) })
  return (
    <input
      type="number"
      step="any"
      aria-label={label}
      value={typed.value === value ? typed.text : String(value)}
      onChange={(event) => {
        const number = event.target.valueAsNumber
        const valid = Number.isFinite(number)
        setTyped({ value: valid ? number : value, text: event.target.value })
        if (valid) onChange(number)
      }}
    />
  )
}

/** The component's name: taken as it is typed while it is not empty and no other component has it. */
function NameField({ name, taken, onRename }: { name: string; taken: string[]; onRename: (name: string) => void }) {
  const [typed, setTyped] = useState({ name, text: name })
  const text = typed.name === name ? typed.text : name
  const wanted = text.trim()
  const problem = wanted === '' ? 'A component needs a name.' : wanted !== name && taken.includes(wanted) ? 'Another component has this name.' : ''
  return (
    <label className={styles.field}>
      <span>Name</span>
      <input
        value={text}
        maxLength={NAME_LENGTH}
        aria-invalid={problem !== ''}
        aria-describedby={problem ? 'component-name-problem' : undefined}
        onChange={(event) => {
          const next = event.target.value
          const trimmed = next.trim()
          const free = trimmed !== '' && (trimmed === name || !taken.includes(trimmed))
          setTyped({ name: free ? trimmed : name, text: next })
          if (free && trimmed !== name) onRename(trimmed)
        }}
      />
      {problem && (
        <span id="component-name-problem" className={styles.problem}>
          {problem}
        </span>
      )}
    </label>
  )
}
