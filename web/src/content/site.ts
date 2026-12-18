// Site-wide names and addresses, kept in one place so sections never hard-code them.

const repository = 'https://github.com/code-gihan/semiconductor-fab-challenge'

export const site = {
  name: 'Semiconductor FAB Challenge',
  repository,
  portNotes: `${repository}/blob/main/docs/sharpsim-port.md`,
  smt2020Data: 'https://p2schedgen.fernuni-hagen.de/index.php/downloads/simulation',
} as const

/** In-page section anchors, shared by the sections and the links that point at them. */
export const anchors = {
  decisions: 'decisions',
  stages: 'stages',
  engine: 'engine',
  fab: 'fab',
  sources: 'sources',
} as const
