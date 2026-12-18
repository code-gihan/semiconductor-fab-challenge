// The engine checks every strategy the editor takes in, as the fab and the ranking read it, so the
// editor never holds one they would refuse. The editor shows once the engine has loaded.
import init, { checkStrategy } from '../pkg/sim_wasm'
import type { Strategy } from './strategy'

export const engineLoaded = init()

/** Why the engine refuses `strategy`, or undefined if it takes it. Only once the engine has loaded. */
export function refusal(strategy: Strategy | string): string | undefined {
  try {
    checkStrategy(typeof strategy === 'string' ? strategy : JSON.stringify(strategy))
    return undefined
  } catch (error) {
    return error instanceof Error ? error.message : String(error)
  }
}
