// Site-wide names and addresses, kept in one place so sections never hard-code them.

const owner = 'code-gihan'
const name = 'semiconductor-fab-challenge'
const repository = `https://github.com/${owner}/${name}`

export const site = {
  name: 'Semiconductor FAB Challenge',
  repository,
  portNotes: `${repository}/blob/main/docs/sharpsim-port.md`,
  strategyNotes: `${repository}/blob/main/docs/strategy.md`,
  smt2020Data: 'https://p2schedgen.fernuni-hagen.de/index.php/downloads/simulation',
  /** Where a strategy is submitted: the repository's "Strategy" issue form. */
  submit: `${repository}/issues/new`,
  /** The ranking, which a GitHub Action keeps on the repository's `leaderboard` branch. */
  leaderboard: `https://raw.githubusercontent.com/${owner}/${name}/leaderboard/leaderboard.json`,
} as const

/** In-page section anchors, shared by the sections and the links that point at them. */
export const anchors = {
  decisions: 'decisions',
  stages: 'stages',
  strategy: 'strategy',
  fab: 'fab',
  ranking: 'ranking',
  engine: 'engine',
  sources: 'sources',
} as const
