import { useEffect, useRef } from "react";
import "foliate-js/view.js";
import { Overlayer } from "foliate-js/overlayer.js";
import type { Annotation } from "../api/client";
import { colorCss, type NewAnnotation } from "./annotations";
import type {
  DrawAnnotationDetail,
  FoliateView,
  LoadDetail,
  RelocateDetail,
} from "./foliate-types";
import { marginWidth, type ReaderSettings, readerCss } from "./settings";

export interface SelectionPoint extends NewAnnotation {
  x: number;
  y: number;
}

interface ReaderViewProps {
  blob: File;
  /** Where to open: a CFI, a section href, or null for the start of the book. */
  initialTarget: string | null;
  settings: ReaderSettings;
  annotations: Annotation[];
  onRelocate: (detail: RelocateDetail) => void;
  onSelect: (selection: SelectionPoint | null) => void;
  onReady: (view: FoliateView) => void;
  onError: (message: string) => void;
}

export function ReaderView({
  blob,
  initialTarget,
  settings,
  annotations,
  onRelocate,
  onSelect,
  onReady,
  onError,
}: ReaderViewProps) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<FoliateView | null>(null);
  const applied = useRef<Map<string, Annotation>>(new Map());
  const callbacks = useRef({ onRelocate, onSelect, onReady, onError, settings, annotations });
  callbacks.current = { onRelocate, onSelect, onReady, onError, settings, annotations };

  useEffect(() => {
    const container = host.current;
    if (!container) {
      return;
    }

    const element = document.createElement("foliate-view") as FoliateView;
    container.append(element);
    view.current = element;
    applied.current = new Map();

    let disposed = false;
    const watchedDocs = new WeakSet<Document>();

    const drawAnnotation = (event: Event) => {
      const detail = (event as CustomEvent<DrawAnnotationDetail>).detail;
      const color = colorCss((detail.annotation.color as Annotation["color"]) ?? "yellow");
      const draw =
        detail.annotation.color === "underline" ? Overlayer.underline : Overlayer.highlight;
      detail.draw(draw, { color });
    };

    const watchSelection = (doc: Document, index: number) => {
      if (watchedDocs.has(doc)) {
        return;
      }
      watchedDocs.add(doc);

      // Events inside the iframe do not reach the window; forward the ones the
      // chrome and keyboard shortcuts listen for.
      const forwardedKeys = new Set([
        "ArrowLeft",
        "ArrowRight",
        "PageUp",
        "PageDown",
        " ",
        "Escape",
      ]);
      doc.addEventListener("keydown", (event) => {
        const target = event.target as HTMLElement | null;
        if (
          event.defaultPrevented ||
          !forwardedKeys.has(event.key) ||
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
      doc.addEventListener("pointermove", () => window.dispatchEvent(new Event("pointermove")), {
        passive: true,
      });

      doc.addEventListener("mouseup", () => {
        // Let the browser settle the selection before reading it.
        window.setTimeout(() => {
          const selection = doc.getSelection();
          if (!selection || selection.isCollapsed || selection.rangeCount === 0) {
            callbacks.current.onSelect(null);
            return;
          }
          const range = selection.getRangeAt(0);
          const text = range.toString().trim();
          if (!text) {
            callbacks.current.onSelect(null);
            return;
          }
          const rect = range.getBoundingClientRect();
          const frame = doc.defaultView?.frameElement?.getBoundingClientRect();
          const location = element.lastLocation;
          callbacks.current.onSelect({
            cfi: element.getCFI(index, range),
            text,
            prefix: null,
            suffix: null,
            sectionHref: location?.tocItem?.href ?? null,
            fraction: location?.fraction ?? 0,
            x: (frame?.left ?? 0) + rect.left + rect.width / 2,
            y: (frame?.top ?? 0) + rect.bottom + 8,
          });
        }, 10);
      });
    };

    const handleLoad = (event: Event) => {
      const detail = (event as CustomEvent<LoadDetail>).detail;
      watchSelection(detail.doc, detail.index);
      // A settings change during a page turn may have skipped the layout pass.
      requestAnimationFrame(() => {
        if (!disposed) {
          applyLayout(element, callbacks.current.settings);
        }
      });
    };

    const handleRelocate = (event: Event) => {
      callbacks.current.onRelocate((event as CustomEvent<RelocateDetail>).detail);
    };

    element.addEventListener("load", handleLoad);
    element.addEventListener("relocate", handleRelocate);
    element.addEventListener("draw-annotation", drawAnnotation);

    const open = async () => {
      try {
        await element.open(blob);
        if (disposed) {
          return;
        }
        guardRenderer(element);
        applyStyles(element, callbacks.current.settings);
        // foliate-js only renders after the first navigation.
        await element.goTo(initialTarget ?? 0).catch(() => element.goTo(0).catch(() => undefined));
        if (applyLayout(element, callbacks.current.settings)) {
          const anchor = element.lastLocation?.cfi;
          if (anchor) {
            await element.goTo(anchor).catch(() => undefined);
          }
        }
        callbacks.current.onReady(element);
        for (const annotation of callbacks.current.annotations.filter(isDrawn)) {
          await element.addAnnotation({ value: annotation.cfi, color: annotation.color });
          applied.current.set(annotation.id, annotation);
        }
      } catch (cause) {
        if (!disposed) {
          callbacks.current.onError(
            cause instanceof Error ? cause.message : "Could not open this book",
          );
        }
      }
    };
    void open();

    return () => {
      disposed = true;
      element.removeEventListener("load", handleLoad);
      element.removeEventListener("relocate", handleRelocate);
      element.removeEventListener("draw-annotation", drawAnnotation);
      element.remove();
      view.current = null;
    };
  }, [blob, initialTarget]);

  useEffect(() => {
    const element = view.current;
    if (!element?.renderer) {
      return;
    }
    const anchor = element.lastLocation?.cfi;
    applyStyles(element, settings);
    if (applyLayout(element, settings) && anchor) {
      void element.goTo(anchor);
    }
  }, [settings]);

  useEffect(() => {
    const element = view.current;
    if (!element?.book) {
      return;
    }
    // Bookmarks mark a single position and must not paint over a whole section.
    const next = new Map(
      annotations.filter(isDrawn).map((annotation) => [annotation.id, annotation]),
    );
    for (const [id, annotation] of applied.current) {
      if (!next.has(id)) {
        void element.deleteAnnotation({ value: annotation.cfi });
      }
    }
    for (const annotation of annotations.filter(isDrawn)) {
      const previous = applied.current.get(annotation.id);
      if (!previous || previous.cfi !== annotation.cfi || previous.color !== annotation.color) {
        void element.addAnnotation({ value: annotation.cfi, color: annotation.color });
      }
    }
    applied.current = next;
  }, [annotations]);

  return <div className="reader__stage" ref={host} />;
}

function applyStyles(view: FoliateView, settings: ReaderSettings) {
  view.renderer?.setStyles?.(readerCss(settings));
}

/**
 * foliate's ResizeObserver can fire while a section is being replaced, leaving
 * the paginator to render against a document without a body. Skip that frame;
 * the next navigation or resize renders normally.
 */
function guardRenderer(view: FoliateView) {
  const renderer = view.renderer;
  const render = renderer?.render;
  if (!renderer || !render) {
    return;
  }
  renderer.render = () => {
    try {
      render.call(renderer);
    } catch (cause) {
      console.warn("reader layout skipped", cause);
    }
  };
}

/**
 * Layout attributes make the paginator re-render immediately, so they are only
 * set once a live document exists. Applying them mid-load crashes the engine.
 */
function applyLayout(view: FoliateView, settings: ReaderSettings): boolean {
  const renderer = view.renderer;
  const doc = renderer?.getContents?.()[0]?.doc;
  if (!renderer || !doc?.body) {
    return false;
  }
  renderer.setAttribute("max-column-count", "1");
  renderer.setAttribute("max-inline-size", `${marginWidth(settings.margins)}px`);
  renderer.setAttribute("margin", "56");
  if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    renderer.removeAttribute("animated");
  } else {
    renderer.setAttribute("animated", "");
  }
  return true;
}

function isDrawn(annotation: Annotation): boolean {
  return annotation.kind === "highlight";
}
