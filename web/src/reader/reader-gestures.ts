/** Tap zones, mouse/trackpad swipes and page-edge gestures inside a chapter. */

import type { FoliateView } from "./foliate-types";
import { type TapZone, tapZoneAt } from "./reader-tap";

export type SwipeDirection = "prev" | "next";

interface GestureOptions {
  doc: Document;
  index: number;
  view: FoliateView;
  isCurrent: () => boolean;
  onTap: (zone: TapZone) => void;
  onSwipe: (direction: SwipeDirection) => void;
  onSwipeStart: () => void;
}

const INTERACTIVE = "a, button, input, textarea, select, [contenteditable='true']";

function isInteractive(target: EventTarget | null): boolean {
  return target instanceof Element && Boolean(target.closest(INTERACTIVE));
}

function annotationAt(view: FoliateView, index: number, x: number, y: number): boolean {
  const content = view.renderer
    ?.getContents?.()
    .find((entry) => entry.index === index && entry.overlayer);
  return Boolean(content?.overlayer?.hitTest({ x, y }).length);
}

/** Wire gestures on one loaded chapter document exactly once. */
export function watchDocumentGestures({
  doc,
  index,
  view,
  isCurrent,
  onTap,
  onSwipe,
  onSwipeStart,
}: GestureOptions) {
  let start: { x: number; y: number } | null = null;
  let dragged = false;
  let suppressClick = false;

  const suppress = () => {
    suppressClick = true;
    window.setTimeout(() => {
      suppressClick = false;
    }, 500);
  };

  doc.addEventListener("pointerdown", (event) => {
    if (event.pointerType === "touch" || event.button !== 0 || isInteractive(event.target)) {
      return;
    }
    start = { x: event.clientX, y: event.clientY };
    dragged = false;
  });

  doc.addEventListener("pointermove", (event) => {
    if (!start || event.pointerType === "touch") {
      return;
    }
    if (Math.hypot(event.clientX - start.x, event.clientY - start.y) > 10) {
      dragged = true;
    }
  });

  doc.addEventListener("pointerup", (event) => {
    if (!start || event.pointerType === "touch") {
      start = null;
      return;
    }
    const dx = event.clientX - start.x;
    const dy = event.clientY - start.y;
    start = null;
    if (!isCurrent()) {
      return;
    }
    // A drag that selected text belongs to the selection popover, not a swipe.
    const selection = doc.getSelection();
    if (selection && !selection.isCollapsed) {
      return;
    }
    if (dragged && Math.abs(dx) > 30 && Math.abs(dx) > Math.abs(dy) * 1.5) {
      suppress();
      onSwipe(dx < 0 ? "next" : "prev");
    }
  });

  doc.addEventListener("click", (event) => {
    if (suppressClick || event.defaultPrevented || !isCurrent() || isInteractive(event.target)) {
      return;
    }
    const selection = doc.getSelection();
    if (selection && !selection.isCollapsed) {
      return;
    }
    if (annotationAt(view, index, event.clientX, event.clientY)) {
      return;
    }
    const frame = doc.defaultView?.frameElement?.getBoundingClientRect();
    onTap(tapZoneAt((frame?.left ?? 0) + event.clientX));
  });

  let touchStart: { x: number; y: number; at: number; target: EventTarget | null } | null = null;
  let touchMoved = false;
  let touchSwiped = false;
  doc.addEventListener(
    "touchstart",
    (event) => {
      const touch = event.changedTouches[0];
      if (!touch) {
        return;
      }
      touchStart = {
        x: touch.clientX,
        y: touch.clientY,
        at: performance.now(),
        target: event.target,
      };
      touchMoved = false;
      touchSwiped = false;
    },
    { passive: true },
  );
  doc.addEventListener(
    "touchmove",
    (event) => {
      const touch = event.changedTouches[0];
      if (!touchStart || !touch) {
        return;
      }
      const dx = touch.clientX - touchStart.x;
      const dy = touch.clientY - touchStart.y;
      if (Math.hypot(dx, dy) > 12) {
        touchMoved = true;
      }
      if (!touchSwiped && Math.abs(dx) > 12 && Math.abs(dx) > Math.abs(dy) * 1.2) {
        touchSwiped = true;
        onSwipeStart();
      }
    },
    { passive: true },
  );
  doc.addEventListener(
    "touchend",
    (event) => {
      const start = touchStart;
      const touch = event.changedTouches[0];
      const moved = touchMoved;
      touchStart = null;
      touchMoved = false;
      touchSwiped = false;
      if (!start) {
        return;
      }
      if (moved) {
        suppress();
        return;
      }
      // A long press is a selection gesture, not a page tap.
      if (performance.now() - start.at > 600) {
        return;
      }
      if (!touch || !isCurrent() || isInteractive(start.target)) {
        return;
      }
      if (annotationAt(view, index, touch.clientX, touch.clientY)) {
        return;
      }
      // Stop the engine's touchend snap: a tap must not race a page turn.
      event.stopImmediatePropagation();
      suppress();
      const frame = doc.defaultView?.frameElement?.getBoundingClientRect();
      onTap(tapZoneAt((frame?.left ?? 0) + touch.clientX));
    },
    { capture: true, passive: true },
  );

  let wheelLock = 0;
  doc.addEventListener(
    "wheel",
    (event) => {
      if (
        Math.abs(event.deltaX) < 24 ||
        Math.abs(event.deltaX) <= Math.abs(event.deltaY) ||
        isInteractive(event.target)
      ) {
        return;
      }
      event.preventDefault();
      if (!isCurrent()) {
        return;
      }
      const now = performance.now();
      if (now < wheelLock) {
        return;
      }
      wheelLock = now + 450;
      onSwipe(event.deltaX > 0 ? "next" : "prev");
    },
    { passive: false },
  );
}
