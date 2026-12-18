# semiconductor-fab-challenge

No-code dispatching challenge on a semiconductor FAB production and logistics simulation
(SMT2020 + SMAT2022). Players build dispatching strategies from formulas on a canvas, run the fab
in the browser, and are ranked by queue-time violations as long as the fab keeps flowing.

Site: https://code-gihan.github.io/semiconductor-fab-challenge/

## Status

In development. What runs today:

- `des-engine`, a Rust port of the [SharpSim](https://github.com/kwoo-lee/SharpSim)
  discrete-event simulation library.
- `devs`, classic DEVS models run on des-engine, and `smt2020`, the SMT2020 production model built
  with them.
- `sim-wasm`, their WebAssembly bindings, running in Web Workers on the site.
- The site, with a live benchmark of the engine's three pending-event sets, the strategy editor
  ([JointJS](https://github.com/clientIO/joint) free edition, `@joint/core`), and the SMT2020 fab
  run with the visitor's strategy at once: the engine carries dataset 1.
- The ranking: strategies submitted as GitHub issues are scored by a GitHub Action
  ([`docs/strategy.md`](docs/strategy.md)).

Next: the SMAT2022 transport model, and OHT load in the ranking.

## Layout

```text
crates/
  des-engine/     discrete-event simulation engine (SharpSim port)
  devs/           DEVS atomic and coupled models on des-engine
  smt2020/        the SMT2020 fab as DEVS models: data loading, models, reports
  sim-wasm/       wasm-bindgen bindings of the engine and the fab for the web app
  ranking/        scores submitted strategies and keeps the leaderboard (run by the rank workflow)
docs/
  sharpsim-port.md  how the port maps to SharpSim
  devs-smt2020.md   the DEVS layer, the SMT2020 model and how the site runs it
  strategy.md       strategies, their format and editor, and the ranking
web/              React + TypeScript app (Vite)
  src/
    pages/        one folder per page; each section in its own folder
    components/   shared building blocks (frames, interface fragments, footer, lab panels)
    effects/      anime.js motion recipes and the scope hook that reverts them
    engine/       the Web Workers that run the WASM engine and fab, and their React hooks
    strategy/     the strategy format, its templates and the JointJS editor
    ranking/      the leaderboard the site reads, and how a strategy is submitted
    content/      site text, sources and photo credits
    styles/       design tokens and global styles
.github/
  workflows/deploy.yml          builds and publishes the site to GitHub Pages
  workflows/rank.yml            ranks a strategy submitted as an issue
  ISSUE_TEMPLATE/strategy.yml   the form a strategy is submitted with
```

New pages go in `web/src/pages/` and are routed in `App.tsx`. New motion goes in
`effects/motion.ts` as a recipe, called inside `useAnimeScope` so it is reverted with its component.

## Stack

Rust (edition 2024) compiled to WebAssembly with wasm-bindgen, React 19, TypeScript, Vite,
anime.js, oxlint. Hosted on GitHub Pages.

## Development

Prerequisites: stable Rust with the `wasm32-unknown-unknown` target, `wasm-bindgen-cli` 0.2.130
(the version pinned in `crates/sim-wasm/Cargo.toml`), and Node.js 24.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130

cargo test --workspace          # engine, DEVS and fab tests
cd web
npm ci
npm run dev                     # builds the WASM engine, then starts Vite
npm run build                   # production build in web/dist
npm run lint
npm run e2e                     # end-to-end tests of the deployed site (docs/devs-smt2020.md)
```

Every push to `main` runs the tests, builds the site and deploys it.

## Credits

- SharpSim by Kwanwoo Lee, MIT licence; its notice is kept in
  [`crates/des-engine/LICENSE-SharpSim`](crates/des-engine/LICENSE-SharpSim).
- SMT2020 (Kopp, Hassoun, Kalir and Mönch) and SMAT2022 (Lee, Song, Chang and Park) are the
  models the challenge uses. SMT2020 comes from
  [FernUniversität in Hagen](https://p2schedgen.fernuni-hagen.de/index.php/downloads/simulation);
  its dataset 1 is in [`crates/smt2020/data`](crates/smt2020/data), which the site and the ranking
  both run. The other datasets go in `data/SMT2020` for their tests (see
  [`docs/devs-smt2020.md`](docs/devs-smt2020.md)).
- Photographs from Wikimedia Commons, credited by title, author and licence in
  [`web/src/content/photos.ts`](web/src/content/photos.ts) and in the site's footer.

## License

Not chosen yet.
