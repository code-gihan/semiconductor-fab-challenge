// The research and code this project is built on. Titles, venues and authors are as published.

export interface SourceItem {
  /** A year, or a short key for items that are not publications. */
  key: string
  title: string
  note: string
  people?: string
  href?: string
}

export interface Source {
  name: string
  year: string
  items: SourceItem[]
}

export const sources: Source[] = [
  {
    name: 'SMT2020',
    year: '2020',
    items: [
      {
        key: '2020',
        title: 'SMT2020: A Semiconductor Manufacturing Testbed',
        note: 'IEEE Transactions on Semiconductor Manufacturing 33(4), 522–531',
        people: 'Kopp, Hassoun, Kalir, Mönch',
        href: 'https://ieeexplore.ieee.org/document/9115710',
      },
      {
        key: '2019',
        title: 'A New High-Volume/Low-Mix Simulation Testbed for Semiconductor Manufacturing',
        note: 'Winter Simulation Conference 2019',
        people: 'Hassoun, Kopp, Mönch, Kalir',
      },
      {
        key: '2017',
        title: 'Towards a New Simulation Testbed for Semiconductor Manufacturing',
        note: 'Winter Simulation Conference 2017',
        people: 'Hassoun, Kalir',
      },
      {
        key: 'Data',
        title: 'The SMT2020 datasets',
        note: 'Download page at FernUniversität in Hagen',
        href: 'https://p2schedgen.fernuni-hagen.de/index.php/downloads/simulation',
      },
    ],
  },
  {
    name: 'SMAT2022',
    year: '2023',
    items: [
      {
        key: '2023',
        title: 'SMAT2022',
        note: 'SMT2020 with its automated material handling system; Winter Simulation Conference 2023',
        people: 'Lee, Song, Chang, Park',
        href: 'https://github.com/kwoo-lee/smat2022',
      },
      {
        key: 'Models',
        title: 'HVLM, LVHM, HVLM_E and LVHM_E',
        note: 'The four SMT2020 models, each with its AMHS attributes',
      },
      {
        key: 'Layout',
        title: 'Address, Rail and Bay sheets',
        note: 'Where the rails run and how the fab is cut into bays',
      },
      {
        key: 'Transport',
        title: 'Port, Vehicle and ZCU sheets',
        note: 'Where carriers load, the OHT fleet, and its zone control units',
      },
    ],
  },
  {
    name: 'SharpSim',
    year: '2026',
    items: [
      {
        key: '2026',
        title: 'SharpSim',
        note: 'A discrete-event simulation library for C#, MIT licence',
        people: 'Kwanwoo Lee',
        href: 'https://github.com/kwoo-lee/SharpSim',
      },
      {
        key: 'Port',
        title: 'des-engine',
        note: 'SharpSim’s structure and public API, rewritten in Rust for WebAssembly',
        href: 'https://github.com/code-gihan/semiconductor-fab-challenge/tree/main/crates/des-engine',
      },
      {
        key: 'Lists',
        title: 'Sorted list, MList and multi-tier MList',
        note: 'Three pending-event sets that run events in the same order',
      },
    ],
  },
]
