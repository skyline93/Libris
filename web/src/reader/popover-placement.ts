/** Computes where a popover goes relative to the text it points at. */

import type { AnchorRect, ViewportSize } from "./viewport-rect";

export type PopoverPlacement = "above" | "below";

export interface PopoverSize {
  width: number;
  height: number;
}

export interface PopoverPosition {
  left: number;
  top: number;
  placement: PopoverPlacement;
  /** Horizontal position of the arrow inside the popover, in pixels. */
  arrowX: number;
}

/** Gap between the anchor and the popover body. */
export const POPOVER_GAP = 8;
/** Distance kept from the viewport edges. */
export const VIEWPORT_MARGIN = 8;
/** Half the arrow width plus the corner radius, so the arrow stays on the body. */
export const ARROW_INSET = 14;

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), Math.max(min, max));
}

/**
 * Place a popover next to an anchor rectangle: above when it fits, otherwise
 * below, clamped to the viewport while the arrow keeps aiming at the anchor.
 */
export function placePopover(
  anchor: AnchorRect,
  size: PopoverSize,
  viewport: ViewportSize,
): PopoverPosition {
  const anchorCenterX = (anchor.left + anchor.right) / 2;
  const left = clamp(
    anchorCenterX - size.width / 2,
    VIEWPORT_MARGIN,
    viewport.width - VIEWPORT_MARGIN - size.width,
  );
  const arrowInset = Math.min(ARROW_INSET, size.width / 2);
  const arrowX = clamp(anchorCenterX - left, arrowInset, size.width - arrowInset);

  const aboveTop = anchor.top - POPOVER_GAP - size.height;
  const belowTop = anchor.bottom + POPOVER_GAP;
  const roomAbove = anchor.top - VIEWPORT_MARGIN;
  const roomBelow = viewport.height - VIEWPORT_MARGIN - anchor.bottom;
  const fitsAbove = aboveTop >= VIEWPORT_MARGIN;
  const fitsBelow = belowTop + size.height <= viewport.height - VIEWPORT_MARGIN;

  let placement: PopoverPlacement;
  let top: number;
  if (fitsAbove) {
    placement = "above";
    top = aboveTop;
  } else if (fitsBelow) {
    placement = "below";
    top = belowTop;
  } else if (roomAbove >= roomBelow) {
    placement = "above";
    top = aboveTop;
  } else {
    placement = "below";
    top = belowTop;
  }
  top = clamp(top, VIEWPORT_MARGIN, viewport.height - VIEWPORT_MARGIN - size.height);

  return { left, top, placement, arrowX };
}
