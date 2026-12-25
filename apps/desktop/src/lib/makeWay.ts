/** Where the mini island makes way for the mouse (see src-tauri/src/make_way.rs, which watches it). */
import { COLLAPSED_HEIGHT, HOVER_MARGIN, PILL_TOP_GAP } from './geometry';

/** Sent with whether the mouse is in the zone. */
export const MOUSE_NEAR = 'island://mouse-near';

/** The mini island itself, `width` by `height` at the top edge, and a half circle around its
 * middle. */
export interface MouseZone {
  middle: number;
  width: number;
  height: number;
  radius: number;
}

export function mouseZone(middle: number, islandWidth: number, pill: boolean, radius: number): MouseZone {
  const height = (pill ? PILL_TOP_GAP : 0) + COLLAPSED_HEIGHT + HOVER_MARGIN;
  return { middle, width: islandWidth + 2 * HOVER_MARGIN, height, radius };
}

export function isNear({ middle, width, height, radius }: MouseZone, x: number, y: number): boolean {
  const aside = Math.abs(x - middle);
  return y >= 0 && (Math.hypot(aside, y) <= radius || (aside <= width / 2 && y <= height));
}
