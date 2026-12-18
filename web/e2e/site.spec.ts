import { join } from 'node:path'
import { expect, type Page, test } from '@playwright/test'

const data = process.env.SMT2020_DATA

/** A folder of the SMT2020 AutoSched data. */
const autoSched = (folder: string) => join(data ?? '', 'AutoSched', folder)

const DATASETS = [
  { folder: 'dataset 1/HVLM_Model/HVLM_Model.asd', summary: /^HVLM_Model: 106 tool groups, 1,443 tools, 2 products$/ },
  { folder: 'dataset 2', summary: /^LVHM_Model: 106 tool groups, 1,313 tools, 10 products$/ },
  { folder: 'dataset 3', summary: /^HVLM_E_Model: \d+ tool groups, 1,535 tools, 3 products$/ },
  { folder: 'dataset 4', summary: /^LVHM_E_Model: 106 tool groups, 1,468 tools, 13 products$/ },
]

/** Fails the test on any uncaught error or console error of the page. */
function watchErrors(page: Page) {
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text())
  })
  return errors
}

test.describe('the site', () => {
  let errors: string[]

  test.beforeEach(async ({ page }) => {
    errors = watchErrors(page)
    await page.goto('./')
  })

  test.afterEach(() => expect(errors).toEqual([]))

  test('says what it is and links its sections', async ({ page }) => {
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Semiconductor FAB Challenge')
    const sections = page.getByRole('navigation', { name: 'Sections' })
    for (const [name, anchor] of [
      ['What you decide', '#decisions'],
      ['How it works', '#stages'],
      ['Run the fab', '#fab'],
      ['Sources', '#sources'],
    ]) {
      await expect(sections.getByRole('link', { name })).toHaveAttribute('href', anchor)
    }
  })

  test('runs the engine benchmark', async ({ page }) => {
    const engine = page.locator('#engine')
    await expect(engine.getByText(/^des-engine \d+\.\d+\.\d+, WebAssembly$/)).toBeVisible()
    await engine.getByRole('button', { name: 'Run' }).click()
    await expect(engine.getByText('events per second').locator('..').locator('strong')).toHaveText(/^[\d.]+ M$/)
    const bars = engine.getByRole('list', { name: /^Throughput of each event list/ })
    await expect(bars.getByRole('listitem').filter({ hasText: /^MList/ })).not.toContainText('not run')
  })

  test('puts the strategy first and waits for a model', async ({ page }) => {
    const fab = page.locator('#fab')
    const strategies = fab.getByRole('radiogroup', { name: 'Your strategy' })
    await expect(strategies.getByRole('radio')).toHaveCount(3)
    await expect(strategies.getByRole('radio', { name: 'SMT2020 rules' })).toBeChecked()
    await expect(fab.getByLabel('Run length')).toBeHidden()
    await expect(fab.getByText('No model chosen yet.')).toBeVisible()
    await expect(fab.getByText('SMT2020 on des-engine, WebAssembly')).toBeVisible()
    await expect(fab.getByRole('button', { name: 'Run' })).toBeDisabled()
  })
})

test.describe('the fab on the SMT2020 data', () => {
  test.skip(!data, 'needs the SMT2020 data (SMT2020_DATA)')
  // The figures are read as soon as a run ends: without motion they show their values, not a count.
  test.use({ reducedMotion: 'reduce' })

  let errors: string[]

  test.beforeEach(async ({ page }) => {
    errors = watchErrors(page)
    await page.goto('./#fab')
  })

  test.afterEach(() => expect(errors).toEqual([]))

  test('runs the chosen strategy week by week, the same on every run', async ({ page }) => {
    const fab = page.locator('#fab')
    await fab.locator('input[type=file]').setInputFiles(autoSched(DATASETS[0].folder))
    await expect(fab.getByText(DATASETS[0].summary)).toBeVisible()

    await fab.getByRole('radio', { name: 'Queue-time critical ratio' }).check()
    await fab.getByText('Advanced settings').click()
    await fab.getByLabel('Run length').selectOption('4')

    const run = fab.getByRole('button', { name: /^Run$|^Week \d+ of 4$/ })
    const headline = fab.getByText('of critical queue times violated').locator('..').locator('strong')
    const status = fab.getByRole('status')
    const outcomes = []
    for (let i = 0; i < 2; i++) {
      await run.click()
      await expect(status).toHaveText('Running 4 weeks…')
      await expect(run).toHaveText(/^Week [1-3] of 4$/)
      await expect(run).toHaveText('Run', { timeout: 60_000 })
      outcomes.push({ headline: await headline.textContent(), status: await status.textContent() })
    }

    expect(outcomes[0].headline).toMatch(/^\d+(\.\d)?%$/)
    expect(outcomes[1].headline).toBe(outcomes[0].headline)
    const memory = (status: string | null) => status?.match(/(\d+) MB of WebAssembly memory/)?.[1]
    expect(memory(outcomes[1].status)).toBe(memory(outcomes[0].status))

    for (const figure of ['Lots released', 'Lots completed', 'Mean WIP', 'Mean cycle time', 'Flow factor', 'On-time delivery']) {
      await expect(fab.getByText(figure, { exact: true }).locator('..').locator('dd')).not.toHaveText('–')
    }
    const products = page.getByRole('table').filter({ hasText: 'Mean violation' })
    await expect(products.locator('tbody tr')).toHaveCount(2)
    const queues = page.getByRole('table').filter({ hasText: 'Mean queue' })
    await expect(queues.locator('tbody tr')).toHaveCount(5)
    await fab.getByText('Every week').click()
    await expect(page.getByRole('table').filter({ hasText: 'Lots in the fab' }).locator('tbody tr')).toHaveCount(4)
  })

  test('refuses a folder with no model or several, keeping the model it has', async ({ page }) => {
    const fab = page.locator('#fab')
    const picker = fab.locator('input[type=file]')
    await picker.setInputFiles(autoSched(DATASETS[0].folder))
    await expect(fab.getByText(DATASETS[0].summary)).toBeVisible()

    await picker.setInputFiles(join(data ?? '', 'General Data'))
    await expect(fab.getByRole('alert')).toHaveText(/holds no AutoSched model/)
    await picker.setInputFiles(join(data ?? '', 'AutoSched'))
    await expect(fab.getByRole('alert')).toHaveText('This folder holds 4 AutoSched models: choose one of them.')
    await expect(fab.getByText(DATASETS[0].summary)).toBeVisible()
    await expect(fab.getByRole('button', { name: 'Run' })).toBeEnabled()
  })

  for (const { folder, summary } of DATASETS) {
    test(`loads and runs ${folder}`, async ({ page }) => {
      const fab = page.locator('#fab')
      await fab.locator('input[type=file]').setInputFiles(autoSched(folder))
      await expect(fab.getByText(summary)).toBeVisible({ timeout: 60_000 })
      await fab.getByText('Advanced settings').click()
      await fab.getByLabel('Run length').selectOption('4')
      const run = fab.getByRole('button', { name: /^Run$|^Week \d+ of 4$/ })
      await run.click()
      await expect(run).toHaveText('Run', { timeout: 90_000 })
      await expect(fab.getByText('of critical queue times violated').locator('..').locator('strong')).toHaveText(
        /^\d+(\.\d)?%$/,
      )
      console.log(`${folder}: ${await fab.getByRole('status').textContent()}`)
    })
  }
})
