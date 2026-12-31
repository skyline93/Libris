/** Owns the foliate view and keeps its imperative lifecycle out of React. */

import "foliate-js/view.js";
import type { Annotation } from "../api/client";
import { AnnotationPainter, drawAnnotationEvent } from "./annotation-painter";
import type { FoliateView, LoadDetail, RelocateDetail } from "./foliate-types";
import { applyLayout, applyStyles } from "./layout";
import { watchDocumentGestures } from "./reader-gestures";
import { watchDocumentSelection } from "./reader-selection";
import { EMPTY_LOCATION, INITIAL_SNAPSHOT, ReaderStore } from "./reader-state";
import { type TapZone, watchHostTaps } from "./reader-tap";
import { visiblePositionFraction } from "./reading-position";
import { DEFAULT_SETTINGS, type ReaderSettings } from "./settings";
import { flattenToc, labelOf } from "./toc";

/**
 * The controller is the only place that touches foliate directly. React reads
 * a cached snapshot; an engine event only notifies subscribers when the
 * location, selection or book state actually changed.
 */
export class ReaderController {
  #view: FoliateView | null = null;
  #store = new ReaderStore();
  #settings: ReaderSettings | null = null;
  #settingsKey = "";
  #annotations: Annotation[] = [];
  #painter = new AnnotationPainter();
  #watchedDocs = new WeakSet<Document>();
  #resize: ResizeObserver | null = null;
  #layoutFrame: number | null = null;
  #locationFrame: number | null = null;
  #pendingRelocate: RelocateDetail | null = null;
  #ready = false;
  #generation = 0;
  #onCenterTap: (() => void) | null = null;
  #onPageTurned: (() => void) | null = null;
  #hostTapCleanup: (() => void) | null = null;

  subscribe = (listener: () => void): (() => void) => this.#store.subscribe(listener);

  getSnapshot = () => this.#store.getSnapshot();

  setChromeHandlers(handlers: { onCenterTap: () => void; onPageTurned: () => void } | null) {
    this.#onCenterTap = handlers?.onCenterTap ?? null;
    this.#onPageTurned = handlers?.onPageTurned ?? null;
  }

  setSettings(settings: ReaderSettings) {
    const key = JSON.stringify(settings);
    if (key === this.#settingsKey) {
      return;
    }
    this.#settings = settings;
    this.#settingsKey = key;
    if (this.#ready) {
      if (this.#view) {
        applyStyles(this.#view, settings);
      }
      this.#applyLayout();
    }
  }

  setAnnotations(annotations: Annotation[]) {
    this.#annotations = annotations;
    if (this.#ready) {
      this.#painter.sync(annotations);
    }
  }

  async next() {
    this.clearSelection();
    await this.#view?.next();
  }

  async prev() {
    this.clearSelection();
    await this.#view?.prev();
  }

  async goLeft() {
    this.#onPageTurned?.();
    this.clearSelection();
    await this.#view?.goLeft?.();
  }

  async goRight() {
    this.#onPageTurned?.();
    this.clearSelection();
    await this.#view?.goRight?.();
  }

  #handleTap(zone: TapZone) {
    if (zone === "left") {
      void this.goLeft();
    } else if (zone === "right") {
      void this.goRight();
    } else {
      this.#onCenterTap?.();
    }
  }

  async goTo(target: string | number) {
    this.clearSelection();
    await this.#view?.goTo(target);
  }

  async goToFraction(fraction: number) {
    this.clearSelection();
    await this.#view?.goToFraction(fraction);
  }

  clearSelection() {
    this.#view?.deselect?.();
    this.#store.patch({ selection: null });
  }

  attach(host: HTMLElement) {
    this.detach();
    this.#hostTapCleanup = watchHostTaps(host, (zone) => this.#handleTap(zone));
    const element = document.createElement("foliate-view") as FoliateView;
    host.append(element);
    this.#view = element;
    this.#painter.reset(element);
    element.addEventListener("load", this.#onLoad);
    element.addEventListener("relocate", this.#onRelocate);
    element.addEventListener("draw-annotation", this.#onDrawAnnotation);
    element.addEventListener("create-overlay", this.#onOverlayCreated);
    this.#resize = new ResizeObserver(() => this.#scheduleLayout());
    this.#resize.observe(element);
    this.#store.commit(INITIAL_SNAPSHOT);
  }

  detach() {
    this.#generation += 1;
    if (this.#layoutFrame !== null) {
      window.cancelAnimationFrame(this.#layoutFrame);
      this.#layoutFrame = null;
    }
    if (this.#locationFrame !== null) {
      window.cancelAnimationFrame(this.#locationFrame);
      this.#locationFrame = null;
    }
    this.#resize?.disconnect();
    this.#resize = null;
    this.#hostTapCleanup?.();
    this.#hostTapCleanup = null;
    const element = this.#view;
    this.#view = null;
    this.#ready = false;
    this.#pendingRelocate = null;
    this.#painter.clear();
    if (element) {
      element.close?.();
      element.removeEventListener("load", this.#onLoad);
      element.removeEventListener("relocate", this.#onRelocate);
      element.removeEventListener("draw-annotation", this.#onDrawAnnotation);
      element.removeEventListener("create-overlay", this.#onOverlayCreated);
      element.remove();
    }
    this.#store.commit(INITIAL_SNAPSHOT);
  }

  async open(blob: File, initialTarget: string | null) {
    const element = this.#view;
    if (!element) {
      return;
    }
    const generation = ++this.#generation;
    this.#ready = false;
    this.#painter.reset(element);
    this.#store.commit({
      ...INITIAL_SNAPSHOT,
      status: "opening",
      location: { ...EMPTY_LOCATION },
    });

    try {
      element.close?.();
      await element.open(blob);
      if (!this.#isCurrent(generation, element)) {
        return;
      }
      const settings = this.#settings ?? DEFAULT_SETTINGS;
      applyStyles(element, settings);
      await element
        .goTo(initialTarget ?? 0)
        .catch(() => (initialTarget === null ? undefined : element.goTo(0).catch(() => undefined)));
      if (!this.#isCurrent(generation, element)) {
        return;
      }
      applyLayout(element, settings);
      const anchor = element.lastLocation?.cfi;
      if (anchor) {
        await element.goTo(anchor).catch(() => undefined);
      }
      if (!this.#isCurrent(generation, element)) {
        return;
      }
      this.#ready = true;
      this.#store.commit({
        ...this.#store.getSnapshot(),
        status: "ready",
        error: null,
        toc: flattenToc(element.book?.toc),
      });
      this.#painter.sync(this.#annotations);
    } catch (cause) {
      if (!this.#isCurrent(generation, element)) {
        return;
      }
      this.#store.commit({
        ...this.#store.getSnapshot(),
        status: "error",
        error: cause instanceof Error ? cause.message : "Could not open this book",
      });
    }
  }

  #isCurrent(generation: number, element: FoliateView): boolean {
    return generation === this.#generation && element === this.#view;
  }

  #scheduleLayout() {
    if (!this.#ready || this.#layoutFrame !== null) {
      return;
    }
    this.#layoutFrame = window.requestAnimationFrame(() => {
      this.#layoutFrame = null;
      this.#applyLayout();
    });
  }

  #applyLayout() {
    const settings = this.#settings;
    const element = this.#view;
    if (!settings || !element?.renderer) {
      return;
    }
    applyLayout(element, settings);
  }

  #onLoad = (event: Event) => {
    const detail = (event as CustomEvent<LoadDetail>).detail;
    this.#watchDoc(detail.doc, detail.index);
    this.#scheduleLayout();
    if (this.#ready) {
      this.#painter.repaint();
    }
  };

  #onRelocate = (event: Event) => {
    this.#pendingRelocate = (event as CustomEvent<RelocateDetail>).detail;
    if (this.#locationFrame !== null) {
      return;
    }
    this.#locationFrame = window.requestAnimationFrame(() => {
      this.#locationFrame = null;
      const detail = this.#pendingRelocate;
      this.#pendingRelocate = null;
      if (detail) {
        this.#publishLocation(detail);
      }
    });
  };

  #publishLocation(detail: RelocateDetail) {
    if (!detail.cfi || detail.fraction === null || !Number.isFinite(detail.fraction)) {
      return;
    }
    const element = this.#view;
    if (!element) {
      return;
    }
    const clearsSelection =
      detail.reason === "page" || detail.reason === "snap" || detail.reason === "navigation";
    if (clearsSelection) {
      this.#view?.deselect?.();
    }
    this.#store.commit({
      ...this.#store.getSnapshot(),
      location: {
        cfi: detail.cfi,
        fraction: visiblePositionFraction(element, detail),
        label: labelOf(detail.tocItem?.label),
        href: detail.tocItem?.href ?? null,
      },
      selection: clearsSelection ? null : this.#store.getSnapshot().selection,
    });
    if (detail.reason === "page" || detail.reason === "snap") {
      this.#onPageTurned?.();
    }
  }

  #onDrawAnnotation = (event: Event) => {
    drawAnnotationEvent(event);
  };

  #onOverlayCreated = () => {
    if (this.#ready) {
      this.#painter.repaint();
    }
  };

  #watchDoc(doc: Document, index: number) {
    if (this.#watchedDocs.has(doc)) {
      return;
    }
    this.#watchedDocs.add(doc);
    const element = this.#view;
    if (!element) {
      return;
    }
    watchDocumentSelection({
      doc,
      index,
      view: element,
      isCurrent: () => this.#view === element,
      onSelect: (selection) => this.#store.patch({ selection }),
    });
    watchDocumentGestures({
      doc,
      index,
      view: element,
      isCurrent: () => this.#view === element,
      onTap: (zone) => this.#handleTap(zone),
      onSwipe: (direction) => {
        void (direction === "next" ? this.goRight() : this.goLeft());
      },
      onSwipeStart: () => this.#onPageTurned?.(),
    });
  }
}
