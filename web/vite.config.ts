import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// https://vite.dev/config/
export default defineConfig({
  // GitHub Pages serves the site from https://<owner>.github.io/semiconductor-fab-challenge/
  base: '/semiconductor-fab-challenge/',
  plugins: [react()],
  // The simulation worker is an ES module (new Worker(..., { type: 'module' })).
  worker: { format: 'es' },
})
