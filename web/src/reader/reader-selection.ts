/** Forwards selection, keyboard and pointer events out of a chapter iframe. */

import type { SelectionPoint } from "./annotations";
import type { FoliateView } from "./foliate-types";

const FORWARDED_KEYS = new Set(["ArrowLeft", "ArrowRight", "PageUp", "PageDown", " ", "Escape"]);

interface WatchSelectionOptions {
  doc: Document;
  index: number;
  view: FoliateView;
  isCurrent: () => boolean;
  onSelect: (selection: SelectionPoint | null) => void;
}

/** Wire one chapter document exactly once. */
export function watchDocumentSelection({
  doc,
  index,
  view,
  isCurrent,
  onSelect,
}: WatchSelectionOptions) {
  // Events inside the iframe do not reach the window; forward the ones the
  // chrome and keyboard shortcuts listen for.
  doc.addEventListener("keydown", (event) => {
    const target = event.target as HTMLElement | null;
    if (
      event.defaultPrevented ||
      event.shiftKey ||
      !FORWARDED_KEYS.has(event.key) ||
      target?.closest("input, textarea, select, button, a, [contenteditable='true']")
    ) {
      return;
    }
    event.preventDefault();
    window.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: event.key,
        metaKey: event.metaKey,
        ctrlKey: event.ctrlKey,
        altKey: event.altKey,
        bubbles: true,
        cancelable: true,
      }),
    );
  });
  let pointerDown = false;
  doc.addEventListener("pointerdown", (event) => {
    if (event.pointerType === "mouse") {
      pointerDown = true;
    }
  });
  doc.addEventListener("pointerup", () => {
    pointerDown = false;
  });
  doc.addEventListener(
    "pointermove",
    (event) => {
      // Touch movement is a page swipe and a mouse drag is a selection; neither
      // should wake the chrome over the text being manipulated.
      if (event.pointerType === "mouse" && !pointerDown) {
        window.dispatchEvent(new Event("pointermove"));
      }
    },
    { passive: true },
  );
  doc.addEventListener("mouseup", () => {
    // Let the browser settle the selection before reading it.
    window.setTimeout(() => {
      if (!isCurrent()) {
        return;
      }
      onSelect(readSelection(doc, index, view));
    }, 10);
  });

  let selectionTimer: number | null = null;
  doc.addEventListener("selectionchange", () => {
    if (selectionTimer !== null) {
      window.clearTimeout(selectionTimer);
    }
    selectionTimer = window.setTimeout(() => {
      selectionTimer = null;
      if (!isCurrent()) {
        return;
      }
      const selection = doc.getSelection();
      if (!selection || selection.isCollapsed || selection.rangeCount === 0) {
        onSelect(null);
        return;
      }
      onSelect(readSelection(doc, index, view));
    }, 180);
  });
}

function readSelection(doc: Document, index: number, view: FoliateView): SelectionPoint | null {
  const selection = doc.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) {
    return null;
  }
  const range = selection.getRangeAt(0);
  const text = range.toString().trim();
  if (!text) {
    return null;
  }
  const rect = range.getBoundingClientRect();
  const frame = doc.defaultView?.frameElement?.getBoundingClientRect();
  const location = view.lastLocation;
  return {
    cfi: view.getCFI(index, range),
    text,
    prefix: null,
    suffix: null,
    sectionHref: location?.tocItem?.href ?? null,
    fraction: location?.fraction ?? 0,
    x: (frame?.left ?? 0) + rect.left + rect.width / 2,
    y: (frame?.top ?? 0) + rect.bottom + 8,
  };
}
