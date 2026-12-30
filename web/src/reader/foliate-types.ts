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
}

export interface FoliateRenderer extends HTMLElement {
  setStyles?: (styles: string) => void;
  next?: () => Promise<void>;
  goTo?: (target: unknown) => Promise<void>;
}

export interface RelocateDetail {
  cfi: string;
  fraction: number;
  tocItem?: { label?: string | Record<string, string>; href?: string };
  pageItem?: { label?: string };
  index?: number;
}

export interface FoliateView extends HTMLElement {
  book?: FoliateBook;
  renderer?: FoliateRenderer;
  lastLocation?: RelocateDetail;
  open(book: Blob): Promise<void>;
  goTo(target: string | number): Promise<void>;
  goToFraction(fraction: number): Promise<void>;
  next(distance?: number): Promise<void>;
  prev(distance?: number): Promise<void>;
  goLeft?: () => Promise<void>;
  goRight?: () => Promise<void>;
}

declare global {
  interface HTMLElementTagNameMap {
    "foliate-view": FoliateView;
  }
}
