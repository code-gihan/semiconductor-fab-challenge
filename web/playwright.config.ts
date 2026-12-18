import { defineConfig } from '@playwright/test'

/**
 * End-to-end tests of the site in the installed Chrome. They test the deployed site unless
 * E2E_BASE_URL names another build, such as `npm run preview`. The tests that run the fab read the
 * SMT2020 data from the folder SMT2020_DATA names, as the Rust data tests do, and are skipped
 * without it.
 */
export default defineConfig({
  testDir: 'e2e',
  timeout: 120_000,
  reporter: 'list',
  use: {
    baseURL: process.env.E2E_BASE_URL ?? 'https://code-gihan.github.io/semiconductor-fab-challenge/',
    channel: 'chrome',
  },
})
