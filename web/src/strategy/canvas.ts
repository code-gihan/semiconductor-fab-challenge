// The strategy drawn with JointJS: the waiting lot on the left, the start order on the right and
// the components between, wired output to input. The canvas only shows a strategy; every change
// made on it goes back as an edit, and the strategy that results is shown again.
import { dia, linkTools, shapes } from '@joint/core'
import { COMPARISONS, MEASURES, OPERATIONS, ORDER } from './parts'
import {
  type Component,
  connect,
  disconnect,
  MAX_KEYS,
  type Measure,
  moveComponent,
  reads,
  type Source,
  type Strategy,
  type Target,
} from './strategy'

/** What the inspector shows: the input, the output or one component. */
export type Selection = { kind: 'input' } | { kind: 'output' } | { kind: 'component'; id: string }

export interface CanvasEvents {
  edit: (change: (strategy: Strategy) => Strategy) => void
  select: (selection: Selection) => void
}

/** The drawing's own coordinates; the paper scales them to the width it has. */
const CANVAS = { width: 960, height: 480 }
/** Below this width the drawing keeps its size and its container scrolls. */
const MIN_WIDTH = 720

const HEADER = 44
const ROW = 26
const MEASURE_LIST = Object.keys(MEASURES) as Measure[]
const INPUT = { x: 16, width: 168 }
const OUTPUT = { x: CANVAS.width - 16 - 152, width: 152 }
const COMPONENT_WIDTH = 148

/** The places between the input and the output, in three columns of three. */
const PLACES = 9

/** Where a component without a position is drawn. */
function defaultPosition(index: number): [number, number] {
  return [232 + (index % 3) * 184, 24 + (Math.floor(index / 3) % 3) * 144]
}

/** A place for a new component that no other component covers, or the next place in turn. */
export function freePosition(strategy: Strategy): [number, number] {
  const taken = strategy.nodes.map((component, index) => component.at ?? defaultPosition(index))
  const covered = ([x, y]: [number, number]) => taken.some(([a, b]) => Math.abs(x - a) < 160 && Math.abs(y - b) < 120)
  for (let place = 0; place < PLACES; place++) {
    const position = defaultPosition(place)
    if (!covered(position)) return position
  }
  return defaultPosition(strategy.nodes.length)
}

/** A selection as text: 'input', 'output' or 'component:<id>'. The canvas names its cells so. */
export const selectionKey = (selection: Selection) =>
  selection.kind === 'component' ? `component:${selection.id}` : selection.kind

export function selectionOf(key: dia.Cell.ID): Selection {
  const text = String(key)
  return text === 'input' || text === 'output' ? { kind: text } : { kind: 'component', id: text.slice('component:'.length) }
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

const rowY = (row: number) => HEADER + ROW / 2 + row * ROW
const height = (rows: number) => HEADER + rows * ROW + 8
const port = (group: 'in' | 'out', id: string, label: string, x: number, row: number) => ({
  id,
  group,
  position: { args: { x, y: rowY(row) } },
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

function cells(strategy: Strategy, selection: Selection): dia.Cell[] {
  const selected = selectionKey(selection)
  const head = (id: string, title: string, subtitle: string) => ({
    root: { 'data-selected': id === selected },
    title: { text: title },
    subtitle: { text: subtitle },
  })

  const input = new Node.input({
    id: 'input',
    position: { x: INPUT.x, y: 16 },
    size: { width: INPUT.width, height: height(MEASURE_LIST.length) },
    attrs: head('input', 'Waiting lot', 'Input'),
    ports: {
      groups: PORT_GROUPS,
      items: MEASURE_LIST.map((measure, row) => port('out', measure, MEASURES[measure].label, INPUT.width, row)),
    },
  })

  const keyPorts = Math.min(strategy.keys.length + 1, MAX_KEYS)
  const output = new Node.output({
    id: 'output',
    position: { x: OUTPUT.x, y: 16 },
    size: { width: OUTPUT.width, height: height(keyPorts) },
    attrs: head('output', 'Start order', 'Output'),
    ports: {
      groups: PORT_GROUPS,
      items: Array.from({ length: keyPorts }, (_, key) => port('in', `key${key}`, ORDER.key(key), 0, key)),
    },
  })

  const components = strategy.nodes.map((component, index) => {
    const id = selectionKey({ kind: 'component', id: component.id })
    const [x, y] = component.at ?? defaultPosition(index)
    const inputs = OPERATIONS[component.op].inputs
    return new Node.component({
      id,
      position: { x, y },
      size: { width: COMPONENT_WIDTH, height: height(inputs.length) },
      attrs: head(id, component.id, operationTitle(component)),
      ports: {
        groups: PORT_GROUPS,
        items: [
          ...inputs.map((_, i) => port('in', `in${i}`, inputLabel(component, i), 0, i)),
          port('out', 'out', '', COMPONENT_WIDTH, 0),
        ],
      },
    })
  })

  // A wire runs from where an input or a key takes its value; a number has none.
  const wire = (source: Source, target: { id: string; port: string }, ends: Target) => {
    if ('value' in source) return []
    const from =
      'lot' in source ? { id: 'input', port: source.lot } : { id: selectionKey({ kind: 'component', id: source.node }), port: 'out' }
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

  return [input, output, ...components, ...wires]
}

/** The source of a wire drawn from `magnet`: a measure of the waiting lot or a component's result. */
function sourceOf(view: dia.CellView, magnet: SVGElement): Source | undefined {
  const port = view.findAttribute('port', magnet)
  const selection = selectionOf(view.model.id)
  if (!port || selection.kind === 'output') return undefined
  return selection.kind === 'input' ? { lot: port as Measure } : { node: selection.id }
}

/** The input a wire dropped on `magnet` feeds: a key of the start order or a component's input. */
function targetOf(view: dia.CellView, magnet: SVGElement): Target | undefined {
  const port = view.findAttribute('port', magnet)
  const selection = selectionOf(view.model.id)
  if (!port || selection.kind === 'input') return undefined
  return selection.kind === 'output'
    ? { key: Number(port.slice('key'.length)) }
    : { component: selection.id, input: Number(port.slice('in'.length)) }
}

/** Whether wiring `source` to `target` keeps every component computable: none reads its own result. */
function allowed(strategy: Strategy, source: Source, target: Target) {
  if (!('component' in target) || !('node' in source)) return true
  return source.node !== target.component && !reads(strategy, source.node, target.component)
}

/**
 * Draws strategies in `container` and reports what is done to them. `remove` releases the paper,
 * its listeners and the size observer.
 */
export function createCanvas(container: HTMLElement, events: CanvasEvents) {
  let shown: Strategy = { nodes: [], keys: [] }
  const graph = new dia.Graph({}, { cellNamespace: shapes })
  const paper = new dia.Paper({
    model: graph,
    cellViewNamespace: shapes,
    width: CANVAS.width,
    height: CANVAS.height,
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

  const resize = new ResizeObserver(([entry]) => {
    const scale = Math.max(entry.contentRect.width, MIN_WIDTH) / CANVAS.width
    paper.setDimensions(CANVAS.width * scale, CANVAS.height * scale)
    paper.scale(scale)
  })
  resize.observe(container)

  return {
    show(strategy: Strategy, selection: Selection) {
      shown = strategy
      graph.resetCells(cells(strategy, selection))
    },
    remove() {
      resize.disconnect()
      paper.remove()
    },
  }
}
