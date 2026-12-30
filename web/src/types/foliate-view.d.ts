/** foliate-js ships plain ES modules without type declarations. */
declare module "foliate-js/view.js";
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
