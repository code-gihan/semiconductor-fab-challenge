// The strategy drawn with JointJS: the waiting lot and the free tool on the left, the start order on
// the right and the components between, wired output to input. The drawing grows with its
// components. The canvas only shows a strategy; every change made on it goes back as an edit, and
// the strategy that results is shown again.
import { dia, linkTools, shapes } from '@joint/core'
import { type Placed, type PlacedStrategy, positioned } from './layout'
import { COMPARISONS, LOT_MEASURES, OPERATIONS, ORDER, TOOL_MEASURES } from './parts'
import {
  type Component,
  connect,
  disconnect,
  isKeySource,
  type LotMeasure,
  MAX_KEYS,
  moveComponent,
  reads,
  type Source,
  type Strategy,
  type Target,
  type ToolMeasure,
} from './strategy'

/** What the inspector shows: one of the inputs, the output or one component. */
export type Selection = { kind: 'lot' } | { kind: 'tool' } | { kind: 'output' } | { kind: 'component'; id: string }

export interface CanvasEvents {
  edit: (change: (strategy: Strategy) => Strategy) => void
  select: (selection: Selection) => void
}

const HEADER = 44
const ROW = 26
const MARGIN = 16

const rowY = (row: number) => HEADER + ROW / 2 + row * ROW
const height = (rows: number) => HEADER + rows * ROW + 8

/** The inputs, the waiting lot above the free tool. */
const INPUT = { x: MARGIN, width: 168 }
const LOT_Y = MARGIN
const TOOL_Y = LOT_Y + height(Object.keys(LOT_MEASURES).length) + MARGIN
const COMPONENT_WIDTH = 148
const OUTPUT_WIDTH = 152
/** Between the rightmost component and the output. */
const OUTPUT_GAP = 44

/** The drawing's least size in its own coordinates; it grows with its components. */
const LEAST = { width: 960, height: TOOL_Y + height(Object.keys(TOOL_MEASURES).length) + MARGIN }
/** Room below the lowest component, to drag components further down. */
const ROOM_BELOW = 144
/** Below this scale the drawing keeps its size and its container scrolls. */
const MIN_SCALE = 0.75

/** Where the output goes, right of every component, and the size of the drawing. */
function layout(components: Placed[]) {
  const boxes = components.map(({ at: [x, y], op }) => ({
    right: x + COMPONENT_WIDTH,
    bottom: y + height(OPERATIONS[op].inputs.length),
  }))
  const outputX = Math.max(LEAST.width - MARGIN - OUTPUT_WIDTH, ...boxes.map(({ right }) => right + OUTPUT_GAP))
  return {
    outputX,
    size: {
      width: outputX + OUTPUT_WIDTH + MARGIN,
      height: Math.max(LEAST.height, ...boxes.map(({ bottom }) => bottom + ROOM_BELOW)),
    },
  }
}

/** A selection as text: 'lot', 'tool', 'output' or 'component:<id>'. The canvas names its cells so. */
export const selectionKey = (selection: Selection) =>
  selection.kind === 'component' ? `component:${selection.id}` : selection.kind

export function selectionOf(key: dia.Cell.ID): Selection {
  const text = String(key)
  return text === 'lot' || text === 'tool' || text === 'output'
    ? { kind: text }
    : { kind: 'component', id: text.slice('component:'.length) }
}

// Wires run beneath the parts, so that a wire passing a part never covers one of its dots.
const PART_LAYER = 1
const WIRE_LAYER = 0

const node = (type: string) =>
  dia.Element.define(
    `strategy.${type}`,
    {
      z: PART_LAYER,
      attrs: {
        body: { width: 'calc(w)', height: 'calc(h)' },
        title: { x: 12, y: 16, textVerticalAnchor: 'middle' },
        subtitle: { x: 12, y: 32, textVerticalAnchor: 'middle' },
      },
    },
    {
      markup: [
        { tagName: 'rect', selector: 'body', className: 'body' },
        { tagName: 'text', selector: 'title', className: 'title' },
        { tagName: 'text', selector: 'subtitle', className: 'subtitle' },
      ],
    },
  )

const Node = { input: node('Input'), output: node('Output'), component: node('Component') }

const Wire = dia.Link.define(
  'strategy.Wire',
  { z: WIRE_LAYER, attrs: { wrapper: { connection: true }, line: { connection: true } } },
  {
    markup: [
      { tagName: 'path', selector: 'wrapper', className: 'wire-wrapper' },
      { tagName: 'path', selector: 'line', className: 'wire' },
    ],
  },
)

const portGroup = (magnet: true | 'passive', label: { name: string; args: { x: number } }) => ({
  position: { name: 'absolute' },
  markup: [{ tagName: 'circle', selector: 'circle', className: magnet === true ? 'port port-out' : 'port port-in' }],
  attrs: { circle: { r: 6, magnet } },
  label: { markup: [{ tagName: 'text', selector: 'label', className: 'port-label' }], position: label },
})

// Inputs on the left edge, labelled inside; outputs on the right edge, labelled inside.
const PORT_GROUPS = {
  in: portGroup('passive', { name: 'right', args: { x: 14 } }),
  out: portGroup(true, { name: 'left', args: { x: -14 } }),
}

const port = (group: 'in' | 'out', id: string, label: string, x: number, y: number) => ({
  id,
  group,
  position: { args: { x, y } },
  attrs: { label: { text: label } },
})

/** A component's title: its operation, with the comparison an `if` makes. */
export const operationTitle = (component: Component) =>
  component.op === 'if' ? `If A ${COMPARISONS[component.compare ?? 'less']} B` : OPERATIONS[component.op].title

/** An input's label on the canvas: its name, and the number it takes while nothing is wired to it. */
function inputLabel(component: Component, index: number) {
  const name = OPERATIONS[component.op].inputs[index].name
  const source = component.in[index]
  return 'value' in source ? `${name} = ${source.value}` : name
}

function cells(strategy: PlacedStrategy, selection: Selection, outputX: number): dia.Cell[] {
  const selected = selectionKey(selection)
  const head = (id: string, title: string, subtitle: string) => ({
    root: { 'data-selected': id === selected },
    title: { text: title },
    subtitle: { text: subtitle },
  })

  const input = (id: 'lot' | 'tool', y: number, title: string, measures: Record<string, { label: string }>) =>
    new Node.input({
      id,
      position: { x: INPUT.x, y },
      size: { width: INPUT.width, height: height(Object.keys(measures).length) },
      attrs: head(id, title, 'Input'),
      ports: {
        groups: PORT_GROUPS,
        items: Object.entries(measures).map(([measure, { label }], row) => port('out', measure, label, INPUT.width, rowY(row))),
      },
    })

  const keyPorts = Math.min(strategy.keys.length + 1, MAX_KEYS)
  const output = new Node.output({
    id: 'output',
    position: { x: outputX, y: MARGIN },
    size: { width: OUTPUT_WIDTH, height: height(keyPorts) },
    attrs: head('output', 'Start order', 'Output'),
    ports: {
      groups: PORT_GROUPS,
      items: Array.from({ length: keyPorts }, (_, key) =>
        port('in', `key${key}`, ORDER.key(key, strategy.keys[key]?.largest_first), 0, rowY(key)),
      ),
    },
  })

  const components = strategy.nodes.map((component) => {
    const id = selectionKey({ kind: 'component', id: component.id })
    const [x, y] = component.at
    const inputs = OPERATIONS[component.op].inputs
    return new Node.component({
      id,
      position: { x, y },
      size: { width: COMPONENT_WIDTH, height: height(inputs.length) },
      attrs: head(id, component.id, operationTitle(component)),
      ports: {
        groups: PORT_GROUPS,
        items: [
          ...inputs.map((_, i) => port('in', `in${i}`, inputLabel(component, i), 0, rowY(i))),
          // The result leaves by the title, level with no input: a wire passing behind the next
          // part never seems to feed it.
          port('out', 'out', '', COMPONENT_WIDTH, HEADER / 2),
        ],
      },
    })
  })

  // A wire runs from where an input or a key takes its value; a number has none.
  const wire = (source: Source, target: { id: string; port: string }, ends: Target) => {
    if ('value' in source) return []
    const from =
      'lot' in source
        ? { id: 'lot', port: source.lot }
        : 'tool' in source
          ? { id: 'tool', port: source.tool }
          : { id: selectionKey({ kind: 'component', id: source.node }), port: 'out' }
    return [new Wire({ source: from, target, ends })]
  }
  const wires = [
    ...strategy.nodes.flatMap((component) =>
      component.in.flatMap((source, input) =>
        wire(source, { id: selectionKey({ kind: 'component', id: component.id }), port: `in${input}` }, { component: component.id, input }),
      ),
    ),
    ...strategy.keys.flatMap((source, key) => wire(source, { id: 'output', port: `key${key}` }, { key })),
  ]

  return [
    input('lot', LOT_Y, 'Waiting lot', LOT_MEASURES),
    input('tool', TOOL_Y, 'Free tool', TOOL_MEASURES),
    output,
    ...components,
    ...wires,
  ]
}

/** The source of a wire drawn from `magnet`: a measure of an input or a component's result. */
function sourceOf(view: dia.CellView, magnet: SVGElement): Source | undefined {
  const port = view.findAttribute('port', magnet)
  const selection = selectionOf(view.model.id)
  if (!port || selection.kind === 'output') return undefined
  if (selection.kind === 'lot') return { lot: port as LotMeasure }
  return selection.kind === 'tool' ? { tool: port as ToolMeasure } : { node: selection.id }
}

/** The input a wire dropped on `magnet` feeds: a key of the start order or a component's input. */
function targetOf(view: dia.CellView, magnet: SVGElement): Target | undefined {
  const port = view.findAttribute('port', magnet)
  const selection = selectionOf(view.model.id)
  if (!port || selection.kind === 'lot' || selection.kind === 'tool') return undefined
  return selection.kind === 'output'
    ? { key: Number(port.slice('key'.length)) }
    : { component: selection.id, input: Number(port.slice('in'.length)) }
}

/**
 * Whether `source` may feed `target`: a key reads only what varies from lot to lot, and no
 * component reads its own result.
 */
function allowed(strategy: Strategy, source: Source, target: Target) {
  if ('key' in target) return isKeySource(source)
  if (!('node' in source)) return true
  return source.node !== target.component && !reads(strategy, source.node, target.component)
}

/**
 * Draws strategies in `container` and reports what is done to them. `remove` releases the paper,
 * its listeners and the size observer.
 */
export function createCanvas(container: HTMLElement, events: CanvasEvents) {
  let shown: Strategy = { nodes: [], keys: [] }
  let size = LEAST
  let selected: string | undefined
  const graph = new dia.Graph({}, { cellNamespace: shapes })
  const paper = new dia.Paper({
    model: graph,
    cellViewNamespace: shapes,
    width: LEAST.width,
    height: LEAST.height,
    gridSize: 8,
    defaultLink: () => new Wire(),
    defaultConnector: { name: 'smooth' },
    linkPinning: false,
    snapLinks: { radius: 24 },
    markAvailable: true,
    restrictTranslate: true,
    // Only components move; a wire changes by being drawn again or cut.
    interactive: (view) =>
      !view.model.isLink() && { elementMove: selectionOf(view.model.id).kind === 'component', addLinkFromMagnet: true },
    validateConnection: (sourceView, sourceMagnet, targetView, targetMagnet) => {
      if (!sourceMagnet || !targetMagnet || sourceView === targetView) return false
      const source = sourceOf(sourceView, sourceMagnet)
      const target = targetOf(targetView, targetMagnet)
      return source !== undefined && target !== undefined && allowed(shown, source, target)
    },
  })
  container.append(paper.el)

  paper.on('link:connect', (view: dia.LinkView, _event: dia.Event, targetView: dia.CellView, targetMagnet: SVGElement) => {
    const sourceView = view.getEndView('source')
    const sourceMagnet = view.getEndMagnet('source')
    const source = sourceView && sourceMagnet && sourceOf(sourceView, sourceMagnet)
    const target = targetOf(targetView, targetMagnet)
    if (source && target) events.edit((strategy) => connect(strategy, source, target))
  })
  paper.on('element:pointerclick', (view: dia.ElementView) => events.select(selectionOf(view.model.id)))
  paper.on('element:pointerup', (view: dia.ElementView) => {
    const selection = selectionOf(view.model.id)
    if (selection.kind !== 'component') return
    const { x, y } = view.model.position()
    events.edit((strategy) => {
      const at = strategy.nodes.find((component) => component.id === selection.id)?.at
      return at?.[0] === x && at[1] === y ? strategy : moveComponent(strategy, selection.id, [x, y])
    })
  })
  // A wire shows a button that cuts it while the pointer is on it.
  paper.on('link:mouseenter', (view: dia.LinkView) => {
    const ends: Target = view.model.get('ends')
    const cut = new linkTools.Remove({
      distance: '50%',
      markup: [
        { tagName: 'circle', selector: 'button', className: 'wire-cut', attributes: { r: 9, cursor: 'pointer' } },
        { tagName: 'path', selector: 'icon', className: 'wire-cut-icon', attributes: { d: 'M -4 -4 4 4 M -4 4 4 -4' } },
      ],
      action: () => events.edit((strategy) => disconnect(strategy, ends)),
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
    show(strategy: Strategy, selection: Selection) {
      shown = strategy
      const placed = positioned(strategy)
      const drawn = layout(placed.nodes)
      size = drawn.size
      graph.resetCells(cells(placed, selection, drawn.outputX))
      fit()
      // A part chosen anew comes into view; the first part shown leaves the page where it is.
      const key = selectionKey(selection)
      if (selected !== undefined && key !== selected) {
        paper.findViewByModel(key)?.el.scrollIntoView({ block: 'nearest', inline: 'nearest' })
      }
      selected = key
    },
    remove() {
      resize.disconnect()
      paper.remove()
    },
  }
}
