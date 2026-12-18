import { join } from 'node:path'
import { expect, type Locator, type Page, test } from '@playwright/test'

const data = process.env.SMT2020_DATA
const LEADERBOARD = 'https://raw.githubusercontent.com/code-gihan/semiconductor-fab-challenge/leaderboard/leaderboard.json'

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
      ['Build a strategy', '#strategy'],
      ['Run the fab', '#fab'],
      ['Ranking', '#ranking'],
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

  test('opens the editor on the queue-time critical ratio, which the fab waits to run', async ({ page }) => {
    const editor = page.locator('#strategy')
    await expect(parts(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'hot', 'ratio', 'late', 'qtcr', 'cr'])
    await expect(editor.locator('.wire')).toHaveCount(14)
    await expect(editor.getByRole('heading', { name: 'Start order' })).toBeVisible()

    const fab = page.locator('#fab')
    await expect(fab.getByRole('heading', { name: 'Your strategy: Queue-time critical ratio' })).toBeVisible()
    await expect(fab.getByText('Sort by hot, then by Setup (h), then by qtcr, then by cr')).toBeVisible()
    await expect(fab.getByLabel('Run length')).toBeHidden()
    await expect(fab.getByText('No model chosen yet.')).toBeVisible()
    await expect(fab.getByText('SMT2020 on des-engine, WebAssembly')).toBeVisible()
    await expect(fab.getByRole('button', { name: 'Run' })).toBeDisabled()
  })

  test('builds a strategy from a template with the inspector', async ({ page }) => {
    const editor = page.locator('#strategy')
    const fab = page.locator('#fab')
    await editor.getByRole('button', { name: 'SMT2020 rules' }).click()
    await expect(parts(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order'])
    await expect(fab.getByText('No key: each tool group keeps its own SMT2020 rule.')).toBeVisible()

    await editor.getByRole('button', { name: 'Divide' }).click()
    await expect(editor.getByLabel('Part')).toHaveValue('component:c1')
    await editor.getByLabel('A', { exact: true }).selectOption('lot:due_hours')
    await editor.getByLabel('B', { exact: true }).selectOption('lot:work_left_hours')
    await editor.getByLabel('Name', { exact: true }).last().fill('slack')
    await editor.getByLabel('Part').selectOption('output')
    await editor.getByRole('button', { name: 'Add a key' }).click()
    await editor.getByLabel('Sort by', { exact: true }).selectOption('node:slack')
    await editor.getByLabel('Name', { exact: true }).first().fill('Least slack')

    await expect(parts(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'slack'])
    await expect(editor.locator('.wire')).toHaveCount(3)
    await expect(fab.getByRole('heading', { name: 'Your strategy: Least slack' })).toBeVisible()
    await expect(fab.getByText('Sort by slack')).toBeVisible()

    await editor.getByLabel('Part').selectOption('component:slack')
    await editor.getByRole('button', { name: 'Delete slack' }).click()
    await expect(parts(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order'])
    await expect(fab.getByText('No key: each tool group keeps its own SMT2020 rule.')).toBeVisible()
  })

  test('wires parts on the canvas, but never into a loop', async ({ page }) => {
    const editor = page.locator('#strategy')
    await port(editor, 'lot', 'wafers').dragTo(port(editor, 'component:hot', 'in1'))
    await editor.getByLabel('Part').selectOption('component:hot')
    await expect(editor.getByLabel('B', { exact: true })).toHaveValue('lot:wafers')

    // qtcr reads ratio, so ratio may not read qtcr.
    await port(editor, 'component:qtcr', 'out').dragTo(port(editor, 'component:ratio', 'in0'))
    await editor.getByLabel('Part').selectOption('component:ratio')
    await expect(editor.getByLabel('A', { exact: true })).toHaveValue('lot:queue_time_left_hours')
    await expect(editor.locator('.wire')).toHaveCount(15)
  })

  test('wires a dot that another wire passes over', async ({ page }) => {
    const editor = page.locator('#strategy')
    await editor.getByRole('button', { name: 'Hot lots first, then first come', exact: true }).click()
    // The new component lands on the wire from hot to the start order.
    await editor.getByRole('button', { name: 'Subtract', exact: true }).click()
    await port(editor, 'component:c2', 'out').dragTo(port(editor, 'output', 'key1'))
    await expect(page.locator('#fab').getByText('Sort by hot, then by c2')).toBeVisible()
  })

  test('weighs lots by the apparent tardiness cost, largest first', async ({ page }) => {
    const editor = page.locator('#strategy')
    const fab = page.locator('#fab')
    const keys = editor.locator('[model-id="output"] .port-label')
    await editor.getByRole('button', { name: 'Apparent tardiness cost' }).click()
    await expect(parts(editor)).toHaveText([
      'Waiting lot', 'Free tool', 'Start order', 'slack', 'ahead', 'scaled', 'urgency', 'weight', 'atc',
    ])
    await expect(keys).toHaveText(['Sort by', 'then by largest', 'then by'])
    await expect(fab.getByText('Sort by Setup (h), then by largest atc')).toBeVisible()

    await editor.getByLabel('then by, order').selectOption('Smallest first')
    await expect(keys).toHaveText(['Sort by', 'then by', 'then by'])
    await expect(fab.getByText('Sort by Setup (h), then by atc')).toBeVisible()
  })

  test('reads the free tool in a component, never as a key', async ({ page }) => {
    const editor = page.locator('#strategy')
    await editor.getByRole('button', { name: 'SMT2020 rules' }).click()
    await editor.getByRole('button', { name: 'If', exact: true }).click()
    await port(editor, 'tool', 'queue_lots').dragTo(port(editor, 'component:c1', 'in0'))
    await port(editor, 'tool', 'setup_run').dragTo(port(editor, 'output', 'key0'))
    await expect(editor.locator('.wire')).toHaveCount(1)
    await expect(editor.getByLabel('A', { exact: true })).toHaveValue('tool:queue_lots')

    await editor.getByLabel('Part').selectOption('output')
    await editor.getByRole('button', { name: 'Add a key' }).click()
    const key = editor.getByLabel('Sort by', { exact: true })
    await expect(key.locator('option[value^="lot:"]')).toHaveCount(12)
    await expect(key.locator('option[value^="tool:"]')).toHaveCount(0)
  })

  test('opens a strategy written as JSON once the engine takes it', async ({ page }) => {
    const editor = page.locator('#strategy')
    const json = editor.getByLabel('Strategy JSON')
    const open = editor.getByRole('button', { name: 'Open this JSON' })
    await editor.getByText('Strategy as JSON').click()
    await expect(json).toHaveValue(/"name": "Queue-time critical ratio"/)
    await expect(open).toBeDisabled()

    const busy = {
      id: 'busy',
      op: 'if',
      compare: 'greater',
      in: [{ tool: 'queue_lots' }, { value: 20 }, { lot: 'setup_hours' }, { value: 0 }],
    }
    await json.fill(JSON.stringify({ name: 'Tool aware', nodes: [busy], keys: [{ node: 'busy' }, { tool: 'setup_run' }] }))
    await open.click()
    await expect(editor.getByRole('alert')).toHaveText('strategy: key 2 reads the free tool: a key must vary from lot to lot')
    await expect(parts(editor)).toHaveCount(8)

    const keys = [{ node: 'busy' }, { lot: 'age_hours', largest_first: true }]
    await json.fill(JSON.stringify({ name: 'Tool aware', nodes: [busy], keys }))
    await open.click()
    await expect(parts(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'busy'])
    await expect(editor.getByRole('alert')).toBeHidden()
    await expect(page.locator('#fab').getByText('Sort by busy, then by largest Age (h)')).toBeVisible()
  })

  test('makes room for parts added below or dragged right', async ({ page }) => {
    const editor = page.locator('#strategy')
    const paper = editor.locator('.joint-paper')
    const before = await box(paper)
    for (let added = 0; added < 9; added++) await editor.getByRole('button', { name: 'Abs', exact: true }).click()
    const grown = await box(paper)
    const last = await box(editor.locator('[model-id="component:c9"]'))
    expect(grown.height).toBeGreaterThan(before.height)
    expect(last.y + last.height).toBeLessThanOrEqual(grown.y + grown.height)

    const cr = editor.locator('[model-id="component:cr"]')
    const title = await box(cr.locator('.title'))
    await page.mouse.move(title.x + 4, title.y + 4)
    await page.mouse.down()
    await page.mouse.move(title.x + 404, title.y + 4, { steps: 8 })
    await page.mouse.up()
    const moved = await box(cr)
    expect(moved.x + moved.width).toBeLessThan((await box(editor.locator('[model-id="output"]'))).x)
  })

  test('submits the strategy in the editor and opens ranked ones', async ({ page }) => {
    const ranked = {
      name: 'Hot lots first, then first come',
      nodes: [{ id: 'hot', op: 'multiply', in: [{ lot: 'priority' }, { value: -1 }], at: [232, 24] }],
      keys: [{ node: 'hot' }],
    }
    const entry = (name: string, author: string, violated: number, cycleTime: number) => ({
      name,
      author,
      issue: 7,
      submitted: '2026-12-18T10:00:00Z',
      queueTimeViolatedPercent: violated,
      queueTimes: 2061491,
      cycleTimeDays: cycleTime,
      onTimePercent: 76.51,
      strategy: ranked,
    })
    await page.route(LEADERBOARD, (route) =>
      route.fulfill({
        json: {
          scenario: { dataset: 'HVLM_Model', days: 1456, warmupDays: 364, seed: 1, cycleTimeLimitDays: 50.32 },
          entries: [entry(ranked.name, 'someone', 6.853, 41.415), entry('Critical ratio', 'another', 2.65, 196.36)],
        },
      }),
    )
    await page.reload()

    const ranking = page.locator('#ranking')
    const submit = ranking.getByRole('link', { name: 'Submit Queue-time critical ratio' })
    const url = new URL((await submit.getAttribute('href')) ?? '')
    expect(url.origin + url.pathname).toBe('https://github.com/code-gihan/semiconductor-fab-challenge/issues/new')
    expect(url.searchParams.get('template')).toBe('strategy.yml')
    expect(url.searchParams.get('title')).toBe('Strategy: Queue-time critical ratio')
    expect(JSON.parse(url.searchParams.get('strategy') ?? '').keys).toHaveLength(4)

    await expect(
      ranking.getByText(
        'Every strategy runs HVLM_Model for 208 weeks with seed 1; the 156 weeks after a 52-week warm-up are scored. ' +
          'The fab keeps flowing while its mean cycle time stays within 50.32 days, 1.2 times that of the SMT2020 rules; ' +
          'strategies over the limit follow, the shortest cycle time first.',
      ),
    ).toBeVisible()
    const rows = ranking.getByRole('row')
    await expect(rows).toHaveText([/^Rank/, /^1Hot lots first/, 'Over the cycle-time limit: the fab clogs', /^2Critical ratio/])
    const row = rows.filter({ hasText: 'someone' })
    await expect(row.getByRole('cell')).toHaveText([ranked.name, 'someone', '6.85%', '41.4 days', '76.5%', 'Open in the editor'])
    await row.getByRole('button', { name: 'Open in the editor' }).click()
    await expect(parts(page.locator('#strategy'))).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'hot'])
    await expect(page.locator('#fab').getByRole('heading', { name: `Your strategy: ${ranked.name}` })).toBeVisible()
  })

  test('reads the ranking from the repository', async ({ page }) => {
    await expect(page.locator('#ranking').getByText(/^Every strategy runs HVLM_Model for 208 weeks/)).toBeVisible()
  })
})

/** The titles of the parts on the strategy canvas: the two inputs, the output and the components. */
const parts = (editor: Locator) => editor.locator('.joint-element .title')

/** A port of a part on the strategy canvas. */
const port = (editor: Locator, part: string, name: string) => editor.locator(`[model-id="${part}"] [port="${name}"]`)

/** Where `element` is on the page; it must be shown. */
async function box(element: Locator) {
  const found = await element.boundingBox()
  if (!found) throw new Error(`${element} is not shown`)
  return found
}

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
    test(`loads and runs ${folder} by its own rules`, async ({ page }) => {
      await page.locator('#strategy').getByRole('button', { name: 'SMT2020 rules' }).click()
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
