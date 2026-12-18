// Photographs of the fab world, all from Wikimedia Commons under open licences.
// They show the world the simulation models, never this project's own fab.
import cleanRoom from '../assets/photos/clean-room.jpg'
import loadPorts from '../assets/photos/cne-cleanroom-1.jpg'
import shippingBox from '../assets/photos/front-opening-shipping-box-front-side.jpg'
import waferInHand from '../assets/photos/inside-the-cleanroom-iii.jpg'
import waferDies from '../assets/photos/wafer300mm-largeic-testset.jpg'
import track from '../assets/photos/wafertraksystem.jpg'

export interface Photo {
  src: string
  width: number
  height: number
  alt: string
  credit: {
    title: string
    creator?: string
    license: string
    page: string
  }
}

export const photos = {
  lithographyBay: {
    src: cleanRoom,
    width: 1280,
    height: 992,
    alt: 'Two people in cleanroom suits work at process tools in a room lit entirely in yellow.',
    credit: {
      title: 'Clean room',
      creator: 'NASA Glenn Research Center',
      license: 'Public domain',
      page: 'https://commons.wikimedia.org/wiki/File:Clean_room.jpg',
    },
  },
  loadPorts: {
    src: loadPorts,
    width: 1280,
    height: 853,
    alt: 'A worker loads a wafer carrier into load port A of a 300 mm wafer inspection system under yellow light.',
    credit: {
      title: 'CNE cleanroom 1',
      creator: 'Abkorshak',
      license: 'CC BY-SA 4.0',
      page: 'https://commons.wikimedia.org/wiki/File:CNE_cleanroom_1.jpg',
    },
  },
  waferDies: {
    src: waferDies,
    width: 1280,
    height: 960,
    alt: 'Close-up of the dies on a 300 mm test wafer, glowing orange, green and violet.',
    credit: {
      title: 'Wafer300mm-LargeIC-testset',
      creator: 'ISCIX-Ex',
      license: 'CC0',
      page: 'https://commons.wikimedia.org/wiki/File:Wafer300mm-LargeIC-testset.jpg',
    },
  },
  waferInHand: {
    src: waferInHand,
    width: 1280,
    height: 720,
    alt: 'A person in a cleanroom suit and blue gloves inspects a patterned wafer.',
    credit: {
      title: 'Inside the Cleanroom III',
      creator: 'Niftyfiftycat',
      license: 'CC BY-SA 4.0',
      page: 'https://commons.wikimedia.org/wiki/File:Inside_the_Cleanroom_III.jpg',
    },
  },
  shippingBox: {
    src: shippingBox,
    width: 1280,
    height: 960,
    alt: 'A clear front-opening wafer box with its slots and a stack of wafers inside.',
    credit: {
      title: 'Front opening shipping box (front side)',
      creator: 'Cepheiden',
      license: 'CC BY-SA 3.0',
      page: 'https://commons.wikimedia.org/wiki/File:Front_opening_shipping_box_(front_side).jpg',
    },
  },
  track: {
    src: track,
    width: 1280,
    height: 960,
    alt: 'A row of coating and developing modules of a wafer track system in a yellow-lit room.',
    credit: {
      title: 'Wafertraksystem',
      license: 'CC BY-SA 3.0',
      page: 'https://commons.wikimedia.org/wiki/File:Wafertraksystem.jpg',
    },
  },
} satisfies Record<string, Photo>

/** Every photograph, in the order their credits are listed. */
export const allPhotos: Photo[] = Object.values(photos)
