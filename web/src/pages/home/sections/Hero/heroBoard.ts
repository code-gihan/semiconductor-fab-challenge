import type { FrameContent } from '../../../../components/Frame'
import { photos } from '../../../../content/photos'

/** A column of frames that runs the full height of the board, shifted up by `offset` pixels. */
export interface Stack {
  area: 'a' | 'b' | 'f'
  offset: number
  frames: FrameContent[]
}

/**
 * The hero board: three full-height stacks and, in the middle columns, a row of frames above the
 * text panel. Every fact here is true of the fab world or of this project. Captions stay short
 * enough to fit one strip.
 */
export const stacks: Stack[] = [
  {
    area: 'f',
    offset: 70,
    frames: [
      { kind: 'photo', photo: photos.lithographyBay, signature: true, strip: 'light', caption: 'Yellow-light clean room' },
      { kind: 'photo', photo: photos.waferInHand, strip: 'accent', caption: 'Inspecting a wafer' },
    ],
  },
  {
    area: 'a',
    offset: 0,
    frames: [
      { kind: 'photo', photo: photos.loadPorts, strip: 'accent', caption: 'Loading a 300 mm tool' },
      {
        kind: 'fact',
        term: '25',
        text: 'wafers ride in one FOUP from tool to tool.',
        field: 'light',
        strip: 'steel',
        caption: '300 mm fab',
      },
    ],
  },
  {
    area: 'b',
    offset: 90,
    frames: [
      {
        kind: 'fact',
        term: 'QT',
        text: 'Queue time: wait too long between two steps and the lot is at risk.',
        field: 'steel',
        strip: 'muted',
        caption: 'The constraint you race',
      },
      { kind: 'photo', photo: photos.waferDies, strip: 'light', caption: 'Dies on a test wafer' },
    ],
  },
]

/** Frames in the three middle columns, above the panel, each shifted up by `offset` pixels. */
export const middleTop: Array<{ offset: number; frame: FrameContent }> = [
  {
    offset: 40,
    frame: {
      kind: 'fact',
      term: '2',
      text: 'datasets: SMT2020 production and SMAT2022 transport.',
      field: 'accent',
      strip: 'steel',
      caption: 'One fab',
    },
  },
  {
    offset: 130,
    frame: { kind: 'photo', photo: photos.shippingBox, strip: 'muted', caption: 'A wafer shipping box' },
  },
  {
    offset: 20,
    frame: {
      kind: 'fact',
      term: 'OHT',
      text: 'Ceiling vehicles carry FOUPs from port to port.',
      field: 'light',
      strip: 'accent',
      caption: 'SMAT2022',
    },
  },
]
