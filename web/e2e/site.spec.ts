import { expect, type Locator, type Page, test } from '@playwright/test'

const LEADERBOARD = 'https://raw.githubusercontent.com/code-gihan/semiconductor-fab-challenge/leaderboard/leaderboard.json'

/** The fab the site carries: SMT2020 dataset 1. */
const HVLM = /^HVLM_Model: 106 tool groups, 1,443 tools, 2 products$/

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

  test('opens the editor on the queue-time critical ratio, which the fab runs at once', async ({ page }) => {
    const editor = page.locator('#strategy')
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'qtcr', 'cr'])
    await expect(keys(editor)).toHaveText([
      /priority, largest first$/,
      /setup_hours, smallest first$/,
      /qtcr, smallest first$/,
      /cr, smallest first$/,
      /Hold while…$/,
    ])
    await expect(formula(editor, 'cr')).toHaveText('due_hours / work_left_hours')

    const fab = page.locator('#fab')
    await expect(fab.getByRole('heading', { name: 'Your strategy: Queue-time critical ratio' })).toBeVisible()
    await expect(fab.getByText('Sort by priority largest first, then by setup_hours, then by qtcr, then by cr')).toBeVisible()
    await expect(fab.getByText(HVLM)).toBeVisible()
    await expect(fab.getByLabel('Run length')).toBeHidden()
  })

  test('writes a formula in place, with names clicked in, and sorts by it', async ({ page }) => {
    const editor = page.locator('#strategy')
    const fab = page.locator('#fab')
    await editor.getByLabel('Start from').selectOption('SMT2020 rules')
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order'])
    await expect(fab.getByText('No key: each tool group keeps its own SMT2020 rule', { exact: true })).toBeVisible()

    await editor.getByRole('button', { name: 'Add formula' }).click()
    const field = editor.getByLabel('Formula')
    await field.fill('slack = due_hour - work_left_hours')
    await field.press('Enter')
    await expect(editor.getByRole('alert')).toHaveText('strategy: formula "slack": "due_hour" is no measure or formula')

    await field.fill('slack = ')
    await measure(editor, 'due_hours').click()
    await page.keyboard.type(' - ')
    await measure(editor, 'work_left_hours').click()
    await page.keyboard.press('Enter')
    await expect(field).toBeHidden()
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'slack'])
    await expect(formula(editor, 'slack')).toHaveText('due_hours - work_left_hours')

    await port(editor, 'formula:slack', 'out').dragTo(port(editor, 'output', 'key0'))
    await expect(fab.getByText('Sort by slack', { exact: true })).toBeVisible()
    await keys(editor).first().click()
    await expect(fab.getByText('Sort by slack largest first')).toBeVisible()

    // The engine refuses a key that reads the free tool, the same for every lot, or repeats a key.
    await port(editor, 'tool', 'queue_lots').dragTo(port(editor, 'output', 'key1'))
    await expect(editor.getByRole('alert')).toHaveText('strategy: key 2 reads the free tool, which is the same for every lot')
    await port(editor, 'formula:slack', 'out').dragTo(port(editor, 'output', 'key1'))
    await expect(editor.getByRole('alert')).toHaveText('strategy: key 2 orders by "slack", as key 1 does')
    await expect(keys(editor)).toHaveText([/slack, largest first$/, /then by…$/, /Hold while…$/])

    // A name dropped on a key sorts by it, the smallest first.
    await port(editor, 'lot', 'due_hours').dragTo(port(editor, 'output', 'key0'))
    await expect(fab.getByText('Sort by due_hours', { exact: true })).toBeVisible()

    await port(editor, 'lot', 'in_queue_time').dragTo(port(editor, 'output', 'hold'))
    await expect(keys(editor)).toHaveText([/due_hours, smallest first$/, /then by…$/, /Hold while in_queue_time ≠ 0$/])
    await expect(fab.getByText('Sort by due_hours, and a lot waits while in_queue_time is not 0')).toBeVisible()
  })

  test('changes the strategy by shortcuts on the canvas', async ({ page }) => {
    const editor = page.locator('#strategy')
    const fab = page.locator('#fab')
    await editor.getByLabel('Start from').selectOption('Apparent tardiness cost')
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'slack', 'atc'])

    // atc reads slack, so slack stays.
    await editor.locator('[model-id="formula:slack"] .title').click()
    await page.keyboard.press('Delete')
    await expect(editor.getByRole('alert')).toHaveText('atc reads slack: change it first.')

    await page.keyboard.press('Control+C')
    await page.keyboard.press('Control+V')
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'slack', 'atc', 'slack2'])
    await expect(formula(editor, 'slack2')).toHaveText('due_hours - work_left_hours')

    await page.keyboard.press('Enter')
    await editor.getByLabel('Formula').fill('late = max(-slack, 0)')
    await page.keyboard.press('Enter')
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'slack', 'atc', 'late'])
    await expect(formula(editor, 'late')).toHaveText('max(-slack, 0)')

    await page.keyboard.press('Delete')
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'slack', 'atc'])
    await page.keyboard.press('Control+Z')
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'slack', 'atc', 'late'])
    await page.keyboard.press('Control+Z')
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'slack', 'atc', 'slack2'])
    await page.keyboard.press('Control+Y')
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'slack', 'atc', 'late'])

    // A formula renamed is renamed where it is read and sorted by.
    await formula(editor, 'atc').dblclick()
    await editor.getByLabel('Formula').fill('weight = priority / process_hours * exp(max(slack, 0) / -72)')
    await page.keyboard.press('Enter')
    await expect(fab.getByText('Sort by setup_hours, then by weight largest first')).toBeVisible()
    await editor.getByRole('button', { name: 'Undo' }).click()
    await expect(fab.getByText('Sort by setup_hours, then by atc largest first')).toBeVisible()
  })

  test('opens a strategy written as JSON once the engine takes it', async ({ page }) => {
    const editor = page.locator('#strategy')
    const json = editor.getByLabel('Strategy JSON')
    const open = editor.getByRole('button', { name: 'Open this JSON' })
    await editor.getByText('Strategy as JSON').click()
    await expect(json).toHaveValue(/"name": "Queue-time critical ratio"/)
    await expect(open).toBeDisabled()

    const busy = { id: 'busy', formula: 'if(queue_lots > 20, setup_hours, 0)' }
    await json.fill(JSON.stringify({ name: 'Tool aware', nodes: [busy], keys: [{ by: 'busy' }, { by: 'setup_run' }] }))
    await open.click()
    await expect(editor.getByRole('alert')).toHaveText('strategy: key 2 reads the free tool, which is the same for every lot')
    await expect(titles(editor)).toHaveCount(5)

    const keys = [{ by: 'busy' }, { by: 'age_hours', largest_first: true }]
    await json.fill(JSON.stringify({ name: 'Tool aware', nodes: [busy], keys }))
    await open.click()
    await expect(titles(editor)).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'busy'])
    await expect(editor.getByRole('alert')).toBeHidden()
    await expect(page.locator('#fab').getByText('Sort by busy, then by age_hours largest first')).toBeVisible()
  })

  test('makes room for formulas added below or dragged right', async ({ page }) => {
    const editor = page.locator('#strategy')
    const paper = editor.locator('.joint-paper')
    const before = await box(paper)
    for (let added = 0; added < 9; added++) {
      await editor.getByRole('button', { name: 'Add formula' }).click()
      await editor.getByLabel('Formula').fill('priority')
      await page.keyboard.press('Enter')
    }
    const grown = await box(paper)
    const last = await box(editor.locator('[model-id="formula:f9"]'))
    expect(grown.height).toBeGreaterThan(before.height)
    expect(last.y + last.height).toBeLessThanOrEqual(grown.y + grown.height)

    const title = await box(editor.locator('[model-id="formula:cr"] .title'))
    await page.mouse.move(title.x + 4, title.y + 4)
    await page.mouse.down()
    await page.mouse.move(title.x + 404, title.y + 4, { steps: 8 })
    await page.mouse.up()
    const moved = await box(editor.locator('[model-id="formula:cr"]'))
    expect(moved.x + moved.width).toBeLessThan((await box(editor.locator('[model-id="output"]'))).x)
  })

  test('submits the strategy in the editor and opens ranked ones', async ({ page }) => {
    const ranked = {
      name: 'Hot lots first, then first come',
      nodes: [{ id: 'hot', formula: 'priority', at: [328, 24] }],
      keys: [{ by: 'hot', largest_first: true }],
    }
    const run = (seed: number, violated: number, wip: number, cycleTime: number) => ({
      seed,
      queueTimeViolatedPercent: violated,
      queueTimes: 2061491,
      wipMeanLots: wip,
      cycleTimeDays: cycleTime,
      onTimePercent: 76.51,
    })
    const entry = (name: string, author: string, violated: number, wip: number, cycleTime: number) => ({
      name,
      author,
      issue: 7,
      submitted: '2026-12-18T10:00:00Z',
      queueTimeViolatedPercent: violated,
      queueTimeViolatedSd: 0.151,
      queueTimes: 5 * 2061491,
      wipMeanLots: wip,
      cycleTimeDays: cycleTime,
      onTimePercent: 76.51,
      runs: [1, 2, 3, 4, 5].map((seed) => run(seed, violated, wip, cycleTime)),
      strategy: ranked,
    })
    await page.route(LEADERBOARD, (route) =>
      route.fulfill({
        json: {
          scenario: { dataset: 'HVLM_Model', days: 1456, warmupDays: 364, seeds: [1, 2, 3, 4, 5], wipLimitLots: 2833 },
          entries: [
            entry(ranked.name, 'someone', 6.853, 2366.2, 41.415),
            entry('Critical ratio', 'another', 2.65, 11204.7, 196.36),
          ],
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
        'Every strategy runs HVLM_Model for 208 weeks once with each of the seeds 1, 2, 3, 4, 5; the 156 weeks after a ' +
          '52-week warm-up are scored, and the score is the mean over the runs, ± their standard deviation. ' +
          'The fab keeps flowing while it holds at most 2,833 lots on average, finished or not, 1.2 times what the SMT2020 ' +
          'rules hold; strategies over the limit follow, the fewest lots first. ' +
          'The ranking tool scores a strategy file on a computer the same way: see docs/strategy.md.',
      ),
    ).toBeVisible()
    const rows = ranking.getByRole('row')
    await expect(rows).toHaveText([/^Rank/, /^1Hot lots first/, 'Over the WIP limit: the fab clogs', /^2Critical ratio/])
    const row = rows.filter({ hasText: 'someone' })
    await expect(row.getByRole('cell')).toHaveText([
      ranked.name,
      'someone',
      '6.85% ± 0.15',
      '2,366 lots',
      '41.4 days',
      '76.5%',
      'Open in the editor',
    ])
    await row.getByRole('button', { name: 'Open in the editor' }).click()
    await expect(titles(page.locator('#strategy'))).toHaveText(['Waiting lot', 'Free tool', 'Start order', 'hot'])
    await expect(page.locator('#fab').getByRole('heading', { name: `Your strategy: ${ranked.name}` })).toBeVisible()
  })

  test('reads the ranking from the repository', async ({ page }) => {
    await expect(page.locator('#ranking').getByText(/^Every strategy runs HVLM_Model for 208 weeks/)).toBeVisible()
  })
})

/** The titles on the strategy canvas: the two inputs, the start order and the formulas. */
const titles = (editor: Locator) => editor.locator('.joint-element .title')

/** The keys of the start order, each ending in its words. */
const keys = (editor: Locator) => editor.locator('[model-id="output"] .port-label')

/** The formula of formula `id` on the canvas. */
const formula = (editor: Locator, id: string) => editor.locator(`[model-id="formula:${id}"] .formula`)

/** The name of a lot measure on the canvas. */
const measure = (editor: Locator, name: string) => editor.locator(`[model-id="lot"] .joint-port:has([port="${name}"]) .port-label`)

/** A port on the strategy canvas. */
const port = (editor: Locator, cell: string, name: string) => editor.locator(`[model-id="${cell}"] [port="${name}"]`)

/** Where `element` is on the page; it must be shown. */
async function box(element: Locator) {
  const found = await element.boundingBox()
  if (!found) throw new Error(`${element} is not shown`)
  return found
}

test.describe('the fab', () => {
  // The figures are read as soon as a run ends: without motion they show their values, not a count.
  test.use({ reducedMotion: 'reduce' })

  let errors: string[]

  test.beforeEach(async ({ page }) => {
    errors = watchErrors(page)
    await page.goto('./#fab')
  })

  test.afterEach(() => expect(errors).toEqual([]))

  test('runs the strategy again with every change, week by week, the same on every run', async ({ page }) => {
    const fab = page.locator('#fab')
    const status = fab.getByRole('status')
    const headline = fab.getByText('of critical queue times violated').locator('..').locator('strong')
    await expect(fab.getByText(HVLM)).toBeVisible()

    /** Waits for the run a change starts and gives what it ends with. */
    const ran = async (change: () => Promise<unknown>) => {
      await change()
      await expect(status).toHaveText('Running 4 weeks…')
      await expect(status).toHaveText(/DEVS transitions/, { timeout: 60_000 })
      return { headline: await headline.textContent(), status: await status.textContent() }
    }

    await fab.getByText('Advanced settings').click()
    const first = await ran(() => fab.getByLabel('Run length').selectOption('4'))
    const start = page.locator('#strategy').getByLabel('Start from')
    await ran(() => start.selectOption('SMT2020 rules'))
    await expect(fab.getByRole('heading', { name: 'Your strategy: SMT2020 rules' })).toBeVisible()
    const again = await ran(() => start.selectOption('Queue-time critical ratio'))

    expect(first.headline).toMatch(/^\d+(\.\d)?%$/)
    expect(again.headline).toBe(first.headline)
    const memory = (status: string | null) => status?.match(/(\d+) MB of WebAssembly memory/)?.[1]
    expect(memory(again.status)).toBe(memory(first.status))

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
})
