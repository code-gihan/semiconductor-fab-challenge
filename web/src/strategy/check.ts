// The engine checks a strategy written as JSON as the fab and the ranking read it, so the editor
// takes in no strategy they would refuse. The engine loads here on the first check.
import init, { checkStrategy } from '../pkg/sim_wasm'

let engine: ReturnType<typeof init> | undefined

/** Why the engine refuses the strategy written as `json`, or undefined if it takes it. */
export async function refusal(json: string): Promise<string | undefined> {
  engine ??= init()
  await engine
  try {
    checkStrategy(json)
    return undefined
  } catch (error) {
    return error instanceof Error ? error.message : String(error)
  }
}
