/** foliate-js ships plain ES modules without type declarations. */
declare module "foliate-js/view.js" {
  import type { FoliateBook, FoliateOpenOptions } from "../reader/foliate-types";
  export function makeBook(file: Blob, options?: FoliateOpenOptions): Promise<FoliateBook>;
}
declare module "foliate-js/epub.js" {
  export class EPUB {
    constructor(loader: unknown);
    init(options?: { snapshot?: string | null; takeSnapshot?: boolean }): Promise<this>;
    snapshot?: string;
    metadata?: { title?: string | Record<string, string> };
    sections: {
      id: string;
      cfi: string;
      linear?: string;
      size: number;
      pageSpread?: string;
    }[];
    toc?: { href: string; label?: unknown; subitems?: unknown[] }[];
    pageList?: unknown;
    landmarks?: unknown;
    rendition?: unknown;
    media?: unknown;
    dir?: string;
    resolveCFI(cfi: string): { index: number };
    resolveHref(href: string): { index: number } | null;
  }
}
declare module "foliate-js/overlayer.js" {
  export class Overlayer {
    element: SVGElement;
    add(
      key: string,
      range: Range,
      draw: (rects: DOMRectList, options?: unknown) => SVGElement,
      options?: unknown,
    ): void;
    remove(key: string): void;
    redraw(): void;
    hitTest(point: { x: number; y: number }): [string, Range] | [];
    static highlight(rects: DOMRectList, options?: { color?: string }): SVGElement;
    static underline(rects: DOMRectList, options?: { color?: string; width?: number }): SVGElement;
  }
}
