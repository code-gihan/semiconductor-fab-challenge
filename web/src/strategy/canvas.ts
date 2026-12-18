// The strategy drawn with JointJS: the waiting lot and the free tool on the left, the start order on
// the right and the formulas between. A wire runs from every name a formula reads, drawn from the
// formula itself; a wire into the start order is drawn by hand and makes a key or the hold. The
// canvas only shows a strategy: every change made on it goes back as an edit, and the result is
// shown again.
import { type connectors, dia, linkTools, type routers, shapes } from '@joint/core'
import { clearOf, FORMULA_SIZE, GRID, type Placed, positioned } from './layout'
import { LOT_MEASURES, ORDER, TOOL_MEASURES } from './parts'
import {
  flipKey,
  MAX_KEYS,
  moveComponent,
  namesIn,
  removeHold,
  removeKey,
  setHold,
  setKey,
  type Strategy,
} from './strategy'

export interface CanvasEvents {
  edit: (change: (strategy: Strategy) => Strategy) => void
  /** A formula was chosen, or nothing. */
  select: (id: string | undefined) => void
  /** A formula is to be written: one of the strategy's, or a new one at `at`. */
  open: (formula: Placed | { at: [number, number] }) => void
  /**
   * The name of a measure or a formula was pointed at. Returns whether it was taken, as by a formula
   * being written; then the canvas does nothing else with the pointer.
   */
  pick: (name: string) => boolean
}

const HEADER = 40
const ROW = 24
const MARGIN = 16

const rowY = (row: number) => HEADER + ROW / 2 + row * ROW
const height = (rows: number) => HEADER + rows * ROW + 8

const LOT = Object.keys(LOT_MEASURES)
const TOOL = Object.keys(TOOL_MEASURES)

/** The inputs, the waiting lot above the free tool. */
const INPUT = { x: MARGIN, width: 216 }
const LOT_Y = MARGIN
const TOOL_Y = LOT_Y + height(LOT.length) + MARGIN
const OUTPUT_WIDTH = 232
/** Between the rightmost formula and the output. */
const OUTPUT_GAP = 48

/** The drawing's least size in its own coordinates; it grows with its formulas. */
const LEAST = { width: 1024, height: TOOL_Y + height(TOOL.length) + MARGIN }
/** Room below the lowest formula, to drag formulas further down. */
const ROOM_BELOW = 144
/** Below this scale the drawing keeps its size and its container scrolls. */
const MIN_SCALE = 0.75

/** Where the output goes, right of every formula, and the size of the drawing. */
function layout(formulas: Placed[]) {
  const outputX = Math.max(
    LEAST.width - MARGIN - OUTPUT_WIDTH,
    ...formulas.map(({ at: [x] }) => x + FORMULA_SIZE.width + OUTPUT_GAP),
  )
  return {
    outputX,
    size: {
      width: outputX + OUTPUT_WIDTH + MARGIN,
      height: Math.max(LEAST.height, ...formulas.map(({ at: [, y] }) => y + FORMULA_SIZE.height + ROOM_BELOW)),
    },
  }
}

// The canvas names its cells 'lot', 'tool', 'output' and 'formula:<id>', and the output's ports
// 'key<index>' and 'hold'.
const HOLD = 'hold'
const FORMULA = 'formula:'
const formulaCell = (id: string) => `${FORMULA}${id}`
const formulaOf = (cell: dia.Cell.ID) => (String(cell).startsWith(FORMULA) ? String(cell).slice(FORMULA.length) : undefined)

// Wires run beneath the parts, so that a wire passing a part never covers one of its dots.
const PART_LAYER = 1
const WIRE_LAYER = 0

const node = (type: string, texts: string[]) =>
  dia.Element.define(
    `strategy.${type}`,
    {
      z: PART_LAYER,
      attrs: {
        body: { width: 'calc(w)', height: 'calc(h)' },
        title: { x: 12, y: HEADER / 2, textVerticalAnchor: 'middle' },
        // The formula as many lines as the part holds, cut short with an ellipsis.
        formula: {
          x: 12,
          y: HEADER - 4,
          textVerticalAnchor: 'top',
          textWrap: { width: 'calc(w-24)', height: 'calc(h-44)', ellipsis: true },
        },
      },
    },
    {
      markup: [
        { tagName: 'rect', selector: 'body', className: 'body' },
        ...texts.map((selector) => ({ tagName: 'text', selector, className: selector })),
      ],
    },
  )

const Node = {
  input: node('Input', ['title']),
  output: node('Output', ['title']),
  formula: node('Formula', ['title', 'formula']),
}

const wire = (type: string, route?: { router: routers.RouterJSON; connector: connectors.ConnectorJSON }) =>
  dia.Link.define(
    `strategy.${type}`,
    { z: WIRE_LAYER, ...route, attrs: { wrapper: { connection: true }, line: { connection: true } } },
    {
      markup: [
        { tagName: 'path', selector: 'wrapper', className: 'wire-wrapper' },
        { tagName: 'path', selector: 'line', className: 'wire' },
      ],
    },
  )

/**
 * A wire into the start order, which makes a key or the hold, goes round the formulas, so that it
 * never seems to enter one; a wire into a formula only shows what it reads.
 */
const KeyWire = wire('KeyWire', {
  router: { name: 'manhattan', args: { step: GRID, padding: 12, startDirections: ['right'], endDirections: ['left'] } },
  connector: { name: 'rounded' },
})
const ReadWire = wire('ReadWire')

const portGroup = (magnet: true | 'passive', label: { name: string; args: { x: number } }) => ({
  position: { name: 'absolute' },
  markup: [{ tagName: 'circle', selector: 'circle', className: magnet === true ? 'port port-out' : 'port port-in' }],
  attrs: { circle: { r: 6, magnet } },
  label: { markup: [{ tagName: 'text', selector: 'label', className: 'port-label' }], position: label },
})

// Outputs on the right edge, labelled inside; the start order's keys on its left edge, labelled inside.
const PORT_GROUPS = {
  in: portGroup('passive', { name: 'right', args: { x: 14 } }),
  out: portGroup(true, { name: 'left', args: { x: -14 } }),
}

const port = (group: 'in' | 'out', id: string, x: number, y: number, label: string, title?: string) => ({
  id,
  group,
  position: { args: { x, y } },
  attrs: { label: { text: label, title } },
})

/** Where a wire from name `name` starts: a measure of an input or a formula's result. */
function sourceOf(name: string, formulas: Set<string>) {
  if (name in LOT_MEASURES) return { id: 'lot', port: name }
  if (name in TOOL_MEASURES) return { id: 'tool', port: name }
  return formulas.has(name) ? { id: formulaCell(name), port: 'out' } : undefined
}

function cells(strategy: Strategy, selected: string | undefined) {
  const placed = positioned(strategy)
  const { outputX, size } = layout(placed.nodes)
  const ids = new Set(strategy.nodes.map(({ id }) => id))

  const input = (id: 'lot' | 'tool', y: number, title: string, measures: Record<string, string>) =>
    new Node.input({
      id,
      position: { x: INPUT.x, y },
      size: { width: INPUT.width, height: height(Object.keys(measures).length) },
      attrs: { title: { text: title } },
      ports: {
        groups: PORT_GROUPS,
        items: Object.entries(measures).map(([name, meaning], row) => port('out', name, INPUT.width, rowY(row), name, meaning)),
      },
    })

  // The keys, one more while there may be more, then the hold.
  const keyRows = Math.min(strategy.keys.length + 1, MAX_KEYS)
  const output = new Node.output({
    id: 'output',
    position: { x: outputX, y: MARGIN },
    size: { width: OUTPUT_WIDTH, height: height(keyRows + 1) },
    attrs: { title: { text: 'Start order' } },
    ports: {
      groups: PORT_GROUPS,
      items: [
        ...Array.from({ length: keyRows }, (_, index) => {
          const key = strategy.keys[index]
          return key
            ? port('in', `key${index}`, 0, rowY(index), `${key.by}, ${ORDER.direction(key.largest_first)}`, 'Click to turn the order')
            : port('in', `key${index}`, 0, rowY(index), `${ORDER.key(index)}…`, 'Drag a name here to sort by it')
        }),
        port('in', HOLD, 0, rowY(keyRows), ORDER.hold(strategy.hold), `${ORDER.holdMeaning} Drag a name here to hold by it.`),
      ],
    },
  })

  const formulas = placed.nodes.map(
    ({ id, formula, at: [x, y] }) =>
      new Node.formula({
        id: formulaCell(id),
        position: { x, y },
        size: FORMULA_SIZE,
        attrs: {
          root: { 'data-selected': id === selected, title: `${id} = ${formula}` },
          title: { text: id },
          formula: { text: formula },
        },
        ports: { groups: PORT_GROUPS, items: [port('out', 'out', FORMULA_SIZE.width, HEADER / 2, '')] },
      }),
  )

  const reads = strategy.nodes.flatMap(({ id, formula }) =>
    [...new Set(namesIn(formula))].flatMap((name) => {
      const source = sourceOf(name, ids)
      return source ? [new ReadWire({ source, target: { id: formulaCell(id), anchor: { name: 'left' } } })] : []
    }),
  )
  const keys = strategy.keys.flatMap(({ by }, index) => {
    const source = sourceOf(by, ids)
    return source ? [new KeyWire({ source, target: { id: 'output', port: `key${index}` }, key: index })] : []
  })
  const holdSource = strategy.hold === undefined ? undefined : sourceOf(strategy.hold, ids)
  const hold = holdSource ? [new KeyWire({ source: holdSource, target: { id: 'output', port: HOLD }, hold: true })] : []

  return {
    size,
    cells: [
      input('lot', LOT_Y, 'Waiting lot', LOT_MEASURES),
      input('tool', TOOL_Y, 'Free tool', TOOL_MEASURES),
      output,
      ...formulas,
      ...reads,
      ...keys,
      ...hold,
    ],
  }
}

/** The port at `target`, its dot or its label: JointJS marks the dot of a port with its id. */
const portAt = (target: Element) => target.closest('.joint-port')?.querySelector('[port]')?.getAttribute('port') ?? undefined

/** The name at `target` on `view`: a measure of an input or a formula. */
function nameAt(view: dia.CellView, target: Element): string | undefined {
  const formula = formulaOf(view.model.id)
  if (formula !== undefined) return formula
  const id = String(view.model.id)
  return id === 'lot' || id === 'tool' ? portAt(target) : undefined
}

/** The key of the start order at `target`, if it is one, or `HOLD` for the hold. */
function keyAt(view: dia.CellView, target: Element): number | typeof HOLD | undefined {
  const port = view.model.id === 'output' ? portAt(target) : undefined
  if (port === undefined || port === HOLD) return port
  return Number(port.slice('key'.length))
}

/**
 * Draws strategies in `container` and reports what is done to them. `remove` releases the paper,
 * its listeners and the size observer.
 */
export function createCanvas(container: HTMLElement, events: CanvasEvents) {
  let shown: Strategy = { nodes: [], keys: [] }
  let size = LEAST
  const graph = new dia.Graph({}, { cellNamespace: shapes })
  const paper = new dia.Paper({
    model: graph,
    cellViewNamespace: shapes,
    width: LEAST.width,
    height: LEAST.height,
    gridSize: GRID,
    defaultLink: () => new KeyWire(),
    defaultConnector: { name: 'smooth' },
    linkPinning: false,
    snapLinks: { radius: 24 },
    markAvailable: true,
    restrictTranslate: true,
    // Formulas move; a key changes by being drawn again, turned or cut.
    interactive: (view) =>
      !view.model.isLink() && { elementMove: formulaOf(view.model.id) !== undefined, addLinkFromMagnet: true },
    // Any name may go to a key or the hold; the engine says why it refuses one.
    validateConnection: (sourceView, sourceMagnet, targetView, targetMagnet) => {
      if (!sourceMagnet || !targetMagnet) return false
      return keyAt(targetView, targetMagnet) !== undefined && nameAt(sourceView, sourceMagnet) !== undefined
    },
  })
  container.append(paper.el)

  // A name pointed at while a formula is written goes into the formula, and nowhere else.
  const pick = (event: PointerEvent) => {
    const target = event.target as Element
    const view = paper.findView<dia.ElementView>(target)
    const name = view && nameAt(view, target)
    if (name !== undefined && events.pick(name)) {
      event.preventDefault()
      event.stopPropagation()
    }
  }
  container.addEventListener('pointerdown', pick, { capture: true })

  paper.on('link:connect', (view: dia.LinkView, _event: dia.Event, targetView: dia.CellView, targetMagnet: SVGElement) => {
    const source = view.getEndView('source')
    const magnet = view.getEndMagnet('source')
    const name = source && magnet ? nameAt(source, magnet) : undefined
    const key = keyAt(targetView, targetMagnet)
    if (name === undefined || key === undefined) return
    events.edit((strategy) => (key === HOLD ? setHold(strategy, name) : setKey(strategy, key, name)))
  })
  paper.on('element:pointerclick', (view: dia.ElementView, event: dia.Event) => {
    const key = keyAt(view, event.target as Element)
    if (typeof key === 'number' && key < shown.keys.length) events.edit((strategy) => flipKey(strategy, key))
    events.select(formulaOf(view.model.id))
  })
  paper.on('blank:pointerclick', () => events.select(undefined))
  paper.on('element:pointerdblclick', (view: dia.ElementView) => {
    const formula = positioned(shown).nodes.find(({ id }) => id === formulaOf(view.model.id))
    if (formula) events.open(formula)
  })
  paper.on('blank:pointerdblclick', (_event: dia.Event, x: number, y: number) =>
    events.open({ at: [Math.round(x - FORMULA_SIZE.width / 2), Math.round(y - HEADER / 2)] }),
  )
  paper.on('element:pointerup', (view: dia.ElementView) => {
    const id = formulaOf(view.model.id)
    if (id === undefined) return
    const { x, y } = view.model.position()
    events.edit((strategy) => {
      const at = strategy.nodes.find((component) => component.id === id)?.at
      // A formula dropped on another moves on below it.
      return at?.[0] === x && at[1] === y ? strategy : moveComponent(strategy, id, clearOf(strategy, id, [x, y]))
    })
  })
  // The wire of a key or the hold shows a button that cuts it while the pointer is on it.
  paper.on('link:mouseenter', (view: dia.LinkView) => {
    const key: number | undefined = view.model.get('key')
    const hold: boolean = view.model.get('hold') === true
    if (key === undefined && !hold) return
    const cut = new linkTools.Remove({
      distance: '50%',
      markup: [
        { tagName: 'circle', selector: 'button', className: 'wire-cut', attributes: { r: 9, cursor: 'pointer' } },
        { tagName: 'path', selector: 'icon', className: 'wire-cut-icon', attributes: { d: 'M -4 -4 4 4 M -4 4 4 -4' } },
      ],
      action: () => events.edit((strategy) => (key === undefined ? removeHold(strategy) : removeKey(strategy, key))),
    })
    view.addTools(new dia.ToolsView({ tools: [cut] }))
  })
  paper.on('link:mouseleave', (view: dia.LinkView) => view.removeTools())

  // The drawing as wide as its container, down to the least scale.
  const fit = () => {
    const scale = Math.max(container.clientWidth / size.width, MIN_SCALE)
    paper.scale(scale)
    paper.setDimensions(size.width * scale, size.height * scale)
  }
  const resize = new ResizeObserver(fit)
  resize.observe(container)

  return {
    show(strategy: Strategy, selected: string | undefined) {
      shown = strategy
      const drawn = cells(strategy, selected)
      size = drawn.size
      graph.resetCells(drawn.cells)
      fit()
    },
    /** Where the point `at` of the drawing is, in pixels from the drawing's top left corner. */
    pixel([x, y]: [number, number]) {
      return paper.localToPaperPoint(x, y)
    },
    remove() {
      container.removeEventListener('pointerdown', pick, { capture: true })
      resize.disconnect()
      paper.remove()
    },
  }
}
