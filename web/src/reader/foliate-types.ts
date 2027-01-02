/** Minimal typings for the foliate-js custom element used by the reader. */

export interface FoliateTocItem {
  label: string | Record<string, string>;
  href: string;
  subitems?: FoliateTocItem[];
}

export interface FoliateBook {
  toc?: FoliateTocItem[];
  pageList?: FoliateTocItem[];
  metadata?: { title?: string | Record<string, string> };
  dir?: string;
  /** Present after a parse that was asked to record one. */
  snapshot?: string;
  sections?: unknown[];
  destroy?: () => void;
}

export interface FoliateOpenOptions {
  snapshot?: string | null;
  takeSnapshot?: boolean;
}

export interface FoliateOverlayer {
  hitTest: (point: { x: number; y: number }) => [string, Range] | [];
}

export interface FoliateRenderer extends HTMLElement {
  setStyles?: (styles: string) => void;
  getContents?: () => { doc: Document; index?: number; overlayer?: FoliateOverlayer }[];
  render?: () => void;
  next?: () => Promise<void>;
  goTo?: (target: unknown) => Promise<void>;
  /** Current page and page count (the engine includes two sentinel pages). */
  page?: number;
  pages?: number;
}

export interface DrawAnnotationDetail {
  // The draw helpers expect typed options; the engine passes them through.
  // biome-ignore lint/suspicious/noExplicitAny: foliate's overloads differ per helper
  draw: (draw: (rects: DOMRectList, options?: any) => SVGElement, options?: any) => void;
  annotation: { value: string; color?: string | null };
  range: Range;
}

export interface ShowAnnotationDetail {
  value: string;
  index: number;
  range: Range;
}

export interface LoadDetail {
  doc: Document;
  index: number;
}

export interface RelocateDetail {
  cfi: string;
  /** Whole-book fraction; the engine can report null before it measures the book. */
  fraction: number | null;
  /** Why the engine relocated: page, snap, navigation, selection, anchor, scroll. */
  reason?: string;
  section?: { current: number; total: number };
  tocItem?: { label?: string | Record<string, string>; href?: string };
  pageItem?: { label?: string };
  index?: number;
}

export interface FoliateView extends HTMLElement {
  book?: FoliateBook;
  renderer?: FoliateRenderer;
  lastLocation?: RelocateDetail;
  open(book: Blob | FoliateBook, options?: FoliateOpenOptions): Promise<void>;
  close?: () => void;
  goTo(target: string | number): Promise<void>;
  goToFraction(fraction: number): Promise<void>;
  next(distance?: number): Promise<void>;
  getCFI(index: number, range: Range): string;
  getSectionFractions?: () => number[];
  deselect?: () => void;
  addAnnotation(
    annotation: { value: string; color?: string | null },
    remove?: boolean,
  ): Promise<unknown>;
  deleteAnnotation(annotation: { value: string }): Promise<unknown>;
  prev(distance?: number): Promise<void>;
  goLeft?: () => Promise<void>;
  goRight?: () => Promise<void>;
}

declare global {
  interface HTMLElementTagNameMap {
    "foliate-view": FoliateView;
  }
}
