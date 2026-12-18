// The strategy as JSON, in the format docs/strategy.md describes: copy it to keep or share the
// strategy, or paste one and open it. The engine checks a pasted strategy before the editor takes it.
import { type Dispatch, type SetStateAction, useState } from 'react'
import { refusal } from './check'
import { positioned } from './layout'
import type { Strategy } from './strategy'
import styles from './StrategyEditor.module.css'

interface Props {
  strategy: Strategy
  onChange: Dispatch<SetStateAction<Strategy>>
}

/** What is typed over `over`, and why the engine refused it, if it did. */
interface Draft {
  over: Strategy
  text: string
  problem?: string
}

export function StrategyJson({ strategy, onChange }: Props) {
  // A strategy changed elsewhere replaces what was typed over the one before.
  const [draft, setDraft] = useState<Draft>()
  const typed = draft?.over === strategy ? draft : undefined
  const text = typed?.text ?? JSON.stringify(strategy, null, 2)

  const open = async () => {
    const problem = await refusal(text).catch((error: unknown) => `The engine could not check it: ${String(error)}`)
    if (problem) {
      setDraft({ over: strategy, text, problem })
      return
    }
    onChange(positioned(JSON.parse(text) as Strategy))
    setDraft(undefined)
  }

  return (
    <details className={styles.json}>
      <summary>Strategy as JSON</summary>
      <p className={styles.hint}>Copy it to keep or share the strategy. Paste one here and open it to edit it on the canvas.</p>
      <textarea
        aria-label="Strategy JSON"
        spellCheck={false}
        rows={14}
        value={text}
        aria-invalid={typed?.problem !== undefined}
        aria-describedby={typed?.problem ? 'strategy-json-problem' : undefined}
        onChange={(event) => setDraft({ over: strategy, text: event.target.value })}
      />
      {typed?.problem && (
        <p id="strategy-json-problem" role="alert" className={styles.problem}>
          {typed.problem}
        </p>
      )}
      <button type="button" className={styles.tool} disabled={!typed} onClick={open}>
        Open this JSON
      </button>
    </details>
  )
}
