/** Maps rectangles inside a chapter iframe to host viewport coordinates. */

export interface AnchorRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface ViewportSize {
  width: number;
  height: number;
}

export interface RectLike {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/**
 * How an iframe sits in the host page. `frame` is the iframe's visual border
 * box (already transformed by ancestors), while the layout sizes and border
 * widths are in the iframe's own untransformed CSS pixels.
 */
export interface FrameMapping {
  frame: RectLike;
  layoutWidth: number;
  layoutHeight: number;
  borderLeft: number;
  borderTop: number;
}

/** Convert an iframe-local rect to host viewport coordinates, honouring scale. */
export function mapRectToViewport(rect: RectLike, mapping: FrameMapping): AnchorRect {
  const frameWidth = mapping.frame.right - mapping.frame.left;
  const frameHeight = mapping.frame.bottom - mapping.frame.top;
  const scaleX = mapping.layoutWidth > 0 ? frameWidth / mapping.layoutWidth : 1;
  const scaleY = mapping.layoutHeight > 0 ? frameHeight / mapping.layoutHeight : 1;
  const originX = mapping.frame.left + mapping.borderLeft * scaleX;
  const originY = mapping.frame.top + mapping.borderTop * scaleY;
  return {
    left: originX + rect.left * scaleX,
    top: originY + rect.top * scaleY,
    right: originX + rect.right * scaleX,
    bottom: originY + rect.bottom * scaleY,
  };
}

/** Smallest rectangle containing every input rectangle. */
export function unionRects(rects: readonly AnchorRect[]): AnchorRect {
  let left = Number.POSITIVE_INFINITY;
  let top = Number.POSITIVE_INFINITY;
  let right = Number.NEGATIVE_INFINITY;
  let bottom = Number.NEGATIVE_INFINITY;
  for (const rect of rects) {
    left = Math.min(left, rect.left);
    top = Math.min(top, rect.top);
    right = Math.max(right, rect.right);
    bottom = Math.max(bottom, rect.bottom);
  }
  return { left, top, right, bottom };
}

/** Whether a host-viewport rect intersects the visible viewport. */
export function intersectsViewport(rect: AnchorRect, viewport: ViewportSize): boolean {
  return (
    rect.right > 0 && rect.bottom > 0 && rect.left < viewport.width && rect.top < viewport.height
  );
}

function frameMapping(frame: HTMLElement): FrameMapping {
  const rect = frame.getBoundingClientRect();
  return {
    frame: { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom },
    layoutWidth: frame.offsetWidth,
    layoutHeight: frame.offsetHeight,
    borderLeft: frame.clientLeft,
    borderTop: frame.clientTop,
  };
}

/**
 * Every non-empty line rectangle of a range in host viewport coordinates.
 * Off-screen fragments (for example columns on other pages) are dropped when
 * at least one fragment is visible.
 */
export function rangeToViewportRects(range: Range, viewport?: ViewportSize): AnchorRect[] {
  const doc = range.startContainer.ownerDocument;
  const frame = doc?.defaultView?.frameElement as HTMLElement | null | undefined;
  if (!doc || !frame) {
    return [];
  }
  const mapping = frameMapping(frame);
  const hostWindow = frame.ownerDocument?.defaultView ?? window;
  const bounds = viewport ?? { width: hostWindow.innerWidth, height: hostWindow.innerHeight };
  const mapped: AnchorRect[] = [];
  for (const rect of Array.from(range.getClientRects())) {
    if (rect.width <= 0 || rect.height <= 0) {
      continue;
    }
    mapped.push(mapRectToViewport(rect, mapping));
  }
  const visible = mapped.filter((rect) => intersectsViewport(rect, bounds));
  return visible.length > 0 ? visible : mapped;
}

/** The host-viewport rectangle a range's popover should point at. */
export function anchorFromRange(range: Range): AnchorRect | null {
  const rects = rangeToViewportRects(range);
  if (rects.length === 0) {
    return null;
  }
  return unionRects(rects);
}
