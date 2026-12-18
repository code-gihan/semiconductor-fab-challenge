import type { CSSProperties } from 'react'
import type { Photo } from '../content/photos'
import styles from './Frame.module.css'

/** The four flat colours of the board; strips and fields rotate through them. */
export type Tone = 'accent' | 'light' | 'steel' | 'muted'

export type FrameContent = { caption: string; strip: Tone } & (
  | { kind: 'photo'; photo: Photo; signature?: boolean }
  | { kind: 'fact'; term: string; text: string; field: Tone }
)

interface FrameProps {
  frame: FrameContent
  className?: string
  style?: CSSProperties
}

/**
 * One frame of the board: a photograph, or a fact set on a flat field, with a coloured strip fused
 * to its bottom edge that names what it shows.
 */
export function Frame({ frame, className = '', style }: FrameProps) {
  return (
    <figure className={`${styles.frame} ${className}`} style={style} data-frame={frame.kind}>
      {frame.kind === 'photo' ? (
        <div className={styles.media} data-signature={frame.signature || undefined}>
          <img
            src={frame.photo.src}
            width={frame.photo.width}
            height={frame.photo.height}
            alt={frame.photo.alt}
            loading={frame.signature ? 'eager' : 'lazy'}
            decoding="async"
          />
        </div>
      ) : (
        <div className={`${styles.fact} ${styles[frame.field]}`}>
          <strong>{frame.term}</strong>
          <span>{frame.text}</span>
        </div>
      )}
      <figcaption className={`${styles.strip} ${styles[frame.strip]}`}>{frame.caption}</figcaption>
    </figure>
  )
}
