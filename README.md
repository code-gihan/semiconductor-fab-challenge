# semiconductor-fab-challenge

No-code dispatching challenge on a semiconductor FAB production and logistics simulation
(SMT2020 + SMAT2022). Players draw dispatching, setup and OHT rules as flowcharts, run the fab in the
browser, and are ranked by queue-time violations first and OHT load second.

Site: https://code-gihan.github.io/semiconductor-fab-challenge/

## Status

In development. What runs today:

- `des-engine`, a Rust port of the [SharpSim](https://github.com/kwoo-lee/SharpSim)
  discrete-event simulation library.
- `sim-wasm`, its WebAssembly bindings, running in a Web Worker on the site.
- The site, with a live benchmark of the engine's three pending-event sets.

Next: the SMT2020 production model and the SMAT2022 transport model, the rule editor
([JointJS](https://github.com/clientIO/joint) free edition, `@joint/core`), and the leaderboard.

## Layout

```text
crates/
  des-engine/     discrete-event simulation engine (SharpSim port)
  sim-wasm/       wasm-bindgen bindings of the engine for the web app
docs/
  sharpsim-port.md  how the port maps to SharpSim
web/              React + TypeScript app (Vite)
  src/
    pages/        one folder per page; each section in its own folder
    components/   shared building blocks (frames, interface fragments, footer)
    effects/      anime.js motion recipes and the scope hook that reverts them
    engine/       the Web Worker that runs the WASM engine, and its React hook
    content/      site text, sources and photo credits
    styles/       design tokens and global styles
.github/workflows/deploy.yml  builds and publishes the site to GitHub Pages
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

cargo test --workspace          # engine tests
cd web
npm ci
npm run dev                     # builds the WASM engine, then starts Vite
npm run build                   # production build in web/dist
npm run lint
```

Every push to `main` runs the tests, builds the site and deploys it.

## Credits

- SharpSim by Kwanwoo Lee, MIT licence; its notice is kept in
  [`crates/des-engine/LICENSE-SharpSim`](crates/des-engine/LICENSE-SharpSim).
- SMT2020 (Kopp, Hassoun, Kalir and Mönch) and SMAT2022 (Lee, Song, Chang and Park) are the
  models the challenge will use; their data is not in this repository yet.
- Photographs from Wikimedia Commons, credited by title, author and licence in
  [`web/src/content/photos.ts`](web/src/content/photos.ts) and in the site's footer.

## License

Not chosen yet.
