/** Owns the foliate view and keeps its imperative lifecycle out of React. */

import "foliate-js/view.js";
import type { Annotation } from "../api/client";
import i18n from "../i18n";
import { readBookSnapshot, saveBookSnapshot } from "../store/bookSnapshots";
import { AnnotationPainter, drawAnnotationEvent } from "./annotation-painter";
import { openBook } from "./book-cache";
import type {
  FoliateView,
  LoadDetail,
  RelocateDetail,
  ShowAnnotationDetail,
} from "./foliate-types";
import { applyLayout, applyStyles } from "./layout";
import { watchDocumentGestures } from "./reader-gestures";
import { watchDocumentSelection } from "./reader-selection";
import { EMPTY_LOCATION, INITIAL_SNAPSHOT, ReaderStore } from "./reader-state";
import { watchHostTaps } from "./reader-tap";
import { visiblePositionFraction } from "./reading-position";
import { DEFAULT_SETTINGS, type ReaderSettings } from "./settings";
import { flattenToc, labelOf } from "./toc";
import { anchorFromRange } from "./viewport-rect";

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
  #onToggleChrome: (() => void) | null = null;
  #onPageTurned: (() => void) | null = null;
  #hostTapCleanup: (() => void) | null = null;
  #suppressSelection = false;

  subscribe = (listener: () => void): (() => void) => this.#store.subscribe(listener);

  getSnapshot = () => this.#store.getSnapshot();

  setChromeHandlers(handlers: { onToggleChrome: () => void; onPageTurned: () => void } | null) {
    this.#onToggleChrome = handlers?.onToggleChrome ?? null;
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
    const active = this.#store.getSnapshot().activeAnnotation;
    if (active) {
      const fresh = annotations.find((annotation) => annotation.id === active.annotation.id);
      if (!fresh || fresh.deleted_at !== null) {
        this.#store.patch({ activeAnnotation: null });
      } else if (fresh !== active.annotation) {
        this.#store.patch({ activeAnnotation: { ...active, annotation: fresh } });
      }
    }
  }

  async next() {
    this.#onPageTurned?.();
    this.clearSelection();
    this.#store.patch({ activeAnnotation: null });
    await this.#view?.next();
  }

  async prev() {
    this.#onPageTurned?.();
    this.clearSelection();
    this.#store.patch({ activeAnnotation: null });
    await this.#view?.prev();
  }

  async goLeft() {
    this.#onPageTurned?.();
    this.clearSelection();
    this.#store.patch({ activeAnnotation: null });
    await this.#view?.goLeft?.();
  }

  async goRight() {
    this.#onPageTurned?.();
    this.clearSelection();
    this.#store.patch({ activeAnnotation: null });
    await this.#view?.goRight?.();
  }

  /** A tap on the page or the stage wakes the chrome; it never turns a page. */
  #handleTap() {
    this.#store.patch({ activeAnnotation: null });
    this.#onToggleChrome?.();
  }

  async goTo(target: string | number) {
    this.clearSelection();
    this.#store.patch({ activeAnnotation: null });
    await this.#view?.goTo(target);
  }

  async goToFraction(fraction: number) {
    this.clearSelection();
    this.#store.patch({ activeAnnotation: null });
    await this.#view?.goToFraction(fraction);
  }

  async goToStart() {
    this.clearSelection();
    this.#store.patch({ activeAnnotation: null });
    await this.#view?.goTo(0);
  }

  async goToEnd() {
    this.clearSelection();
    this.#store.patch({ activeAnnotation: null });
    await this.#view?.goToFraction(1);
  }

  async nextChapter() {
    this.#chapter(1);
  }

  async previousChapter() {
    this.#chapter(-1);
  }

  #chapter(offset: number) {
    const { toc, location } = this.#store.getSnapshot();
    const index = toc.findIndex((item) => item.href === location.href);
    if (index < 0) {
      return;
    }
    const target = toc[index + offset];
    if (target) {
      void this.goTo(target.href);
    }
  }

  clearSelection() {
    this.#view?.deselect?.();
    this.#store.patch({ selection: null });
  }

  dismissAnnotation() {
    this.#store.patch({ activeAnnotation: null });
  }

  attach(host: HTMLElement) {
    this.detach();
    this.#hostTapCleanup = watchHostTaps(host, () => this.#handleTap());
    const element = document.createElement("foliate-view") as FoliateView;
    host.append(element);
    this.#view = element;
    this.#painter.reset(element);
    element.addEventListener("load", this.#onLoad);
    element.addEventListener("relocate", this.#onRelocate);
    element.addEventListener("draw-annotation", this.#onDrawAnnotation);
    element.addEventListener("create-overlay", this.#onOverlayCreated);
    element.addEventListener("show-annotation", this.#onShowAnnotation);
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
      element.removeEventListener("show-annotation", this.#onShowAnnotation);
      element.remove();
    }
    this.#store.commit(INITIAL_SNAPSHOT);
  }

  async open(bookId: string, blob: File, initialTarget: string | null, matchText?: string | null) {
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
      const snapshot = await readBookSnapshot(bookId);
      const book = await openBook(bookId, blob, { snapshot, takeSnapshot: true });
      await element.open(book);
      // A restored book hands no snapshot back; a parsed one does, including
      // when an unusable snapshot made the engine parse again.
      const fresh = element.book?.snapshot;
      if (fresh) {
        void saveBookSnapshot(bookId, fresh);
      }
      if (!this.#isCurrent(generation, element)) {
        return;
      }
      const settings = this.#settings ?? DEFAULT_SETTINGS;
      applyStyles(element, settings);
      // The final layout goes in before the first navigation. Applying it
      // afterwards paginates the whole chapter under the default attributes
      // and then again under the reader's, which doubles the open cost and
      // forces a second goTo to restore the anchor.
      applyLayout(element, settings);
      await element
        .goTo(initialTarget ?? 0)
        .catch(() => (initialTarget === null ? undefined : element.goTo(0).catch(() => undefined)));
      if (!this.#isCurrent(generation, element)) {
        return;
      }
      // The stage can settle its width only after the first render. Re-apply
      // the anchor only when that changed the layout; the paginator keeps its
      // anchor across its own reflows, so the common case stops here.
      if (applyLayout(element, settings)) {
        const anchor = element.lastLocation?.cfi;
        if (anchor) {
          await element.goTo(anchor).catch(() => undefined);
        }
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
      if (matchText) {
        await this.#goToMatch(matchText);
      }
    } catch {
      if (!this.#isCurrent(generation, element)) {
        return;
      }
      this.#store.commit({
        ...this.#store.getSnapshot(),
        status: "error",
        error: i18n.t("reader.couldNotOpen"),
      });
    }
  }

  async #goToMatch(text: string) {
    const element = this.#view;
    const content = element?.renderer?.getContents?.()[0];
    const doc = content?.doc;
    const view = doc?.defaultView;
    if (!element || !content || !doc || !view) {
      return;
    }
    const find = (
      view as unknown as {
        find?: (text: string, caseSensitive: boolean, backwards: boolean, wrap: boolean) => boolean;
      }
    ).find;
    if (!find) {
      return;
    }
    const selection = view.getSelection();
    if (!selection) {
      return;
    }
    this.#suppressSelection = true;
    const start = doc.createRange();
    start.selectNodeContents(doc.body);
    start.collapse(true);
    selection.removeAllRanges();
    selection.addRange(start);
    if (!find.call(view, text, false, false, true) || selection.rangeCount === 0) {
      selection.removeAllRanges();
      return;
    }
    const range = selection.getRangeAt(0);
    const cfi = element.getCFI(content.index ?? 0, range);
    selection.removeAllRanges();
    window.setTimeout(() => {
      this.#suppressSelection = false;
    }, 250);
    await element.goTo(cfi).catch(() => undefined);
    await element.addAnnotation({ value: cfi, color: "yellow" }).catch(() => undefined);
    window.setTimeout(() => {
      if (this.#view === element) {
        void element.deleteAnnotation({ value: cfi });
      }
    }, 3000);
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
    const previous = this.#store.getSnapshot();
    const moved = previous.location.cfi !== null && previous.location.cfi !== detail.cfi;
    this.#store.commit({
      ...previous,
      location: {
        cfi: detail.cfi,
        fraction: visiblePositionFraction(element, detail),
        label: labelOf(detail.tocItem?.label),
        href: detail.tocItem?.href ?? null,
      },
      selection: clearsSelection || moved ? null : previous.selection,
      activeAnnotation: clearsSelection || moved ? null : previous.activeAnnotation,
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

  #onShowAnnotation = (event: Event) => {
    const detail = (event as CustomEvent<ShowAnnotationDetail>).detail;
    const annotation = this.#annotations.find((item) => item.cfi === detail.value);
    if (!annotation) {
      return;
    }
    const anchor = anchorFromRange(detail.range);
    this.#store.patch({
      activeAnnotation: anchor ? { annotation, anchor } : null,
      selection: null,
    });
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
      onSelect: (selection) => {
        if (!this.#suppressSelection) {
          this.#store.patch({ selection });
        }
      },
    });
    watchDocumentGestures({
      doc,
      index,
      view: element,
      isCurrent: () => this.#view === element,
      onTap: () => this.#handleTap(),
      onSwipe: (direction) => {
        void (direction === "next" ? this.goRight() : this.goLeft());
      },
      onSwipeStart: () => this.#onPageTurned?.(),
    });
  }
}
