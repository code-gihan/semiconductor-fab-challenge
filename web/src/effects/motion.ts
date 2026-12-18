// The site's motion recipes, built on anime.js. Call them inside `useAnimeScope` so they are
// scoped to a component and reverted with it. Each recipe only moves transform and opacity, and
// content is never hidden by CSS: if a script fails, everything is simply visible.
import { animate, onScroll, stagger, type TargetsParam } from 'animejs'

/** Plays a linked animation once, when the top of `trigger` passes 88% of the viewport height. */
const whenScrolledTo = (trigger: TargetsParam) =>
  onScroll({ target: trigger, enter: '88% top', repeat: false })

/** The first screen's parts arrive right after load, settled within about 1.2 seconds. */
export function arrive(parts: TargetsParam, distance = 24) {
  animate(parts, {
    opacity: { from: 0 },
    y: { from: distance },
    duration: 600,
    delay: stagger(35),
    ease: 'outCubic',
  })
}

/** The parts of a block rise into place one after another, once, as the block scrolls in. */
export function riseIn(trigger: TargetsParam, parts: TargetsParam, distance = 28) {
  animate(parts, {
    opacity: { from: 0 },
    y: { from: distance },
    duration: 760,
    delay: stagger(75),
    ease: 'outCubic',
    autoplay: whenScrolledTo(trigger),
  })
}

/** Parts slide in sideways from `distance` pixels away, once, as the block scrolls in. */
export function slideIn(trigger: TargetsParam, parts: TargetsParam, distance: number) {
  animate(parts, {
    opacity: { from: 0 },
    x: { from: distance },
    duration: 900,
    delay: stagger(90, { start: 200 }),
    ease: 'outExpo',
    autoplay: whenScrolledTo(trigger),
  })
}

/** Blocks grow up from their bottom edge, one after another, like tools set down in a bay. */
export function growUp(trigger: TargetsParam, blocks: TargetsParam) {
  animate(blocks, {
    scaleY: { from: 0 },
    transformOrigin: '50% 100%',
    duration: 800,
    delay: stagger(60),
    ease: 'outExpo',
    autoplay: whenScrolledTo(trigger),
  })
}

/**
 * The signature move: a frame opens from its bottom edge while the picture inside settles,
 * then the picture keeps drifting slowly so the page always has one living image.
 */
export function shutterOpen(frame: TargetsParam, picture: TargetsParam) {
  animate(frame, {
    clipPath: ['inset(100% 0% 0% 0%)', 'inset(0% 0% 0% 0%)'],
    duration: 1100,
    ease: 'inOutQuart',
  })
  animate(picture, {
    scale: [1.2, 1.08],
    duration: 1500,
    ease: 'outQuart',
  })
  animate(picture, {
    x: ['-2.5%', '2.5%'],
    duration: 16000,
    delay: 1500,
    ease: 'inOutSine',
    loop: true,
    alternate: true,
  })
}

/** Counts a text node up from zero to `value`, writing each frame through `format`. */
export function countUp(text: Text, value: number, format: (n: number) => string) {
  const counter = { n: 0 }
  animate(counter, {
    n: value,
    duration: 1100,
    ease: 'outExpo',
    onUpdate: () => {
      text.nodeValue = format(counter.n)
    },
  })
}

/** A bar fills from its left edge to its set width. */
export function fillBar(bars: TargetsParam) {
  animate(bars, {
    scaleX: { from: 0 },
    transformOrigin: '0% 50%',
    duration: 900,
    delay: stagger(80),
    ease: 'outExpo',
  })
}
