import type { FoliateView } from "./foliate-types";
import { marginWidth, type ReaderSettings, readerCss, resolveColumns } from "./settings";

export function applyStyles(view: FoliateView, settings: ReaderSettings) {
  view.renderer?.setStyles?.(readerCss(settings));
}

/**
 * foliate's ResizeObserver can fire while a section is being replaced, leaving
 * the paginator to render against a document without a body. Skip that frame;
 * the next navigation or resize renders normally.
 */
export function guardRenderer(view: FoliateView) {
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
export function applyLayout(view: FoliateView, settings: ReaderSettings): boolean {
  const renderer = view.renderer;
  const doc = renderer?.getContents?.()[0]?.doc;
  if (!renderer || !doc?.body) {
    return false;
  }
  const columns = String(resolveColumns(settings, view.clientWidth));
  const previous = renderer.getAttribute("max-column-count");
  // The paginator leaves all vertical space to its margins by default, which
  // collapses the page into a short band. The reader draws its own insets, so
  // the margin stays at zero and the columns fill the full stage height.
  renderer.setAttribute("margin", "0");
  renderer.setAttribute("max-block-size", "100%");
  renderer.setAttribute("max-column-count", columns);
  renderer.setAttribute("max-inline-size", `${marginWidth(settings.margins)}px`);
  // Changing the column count only swaps a CSS variable, unlike the inline
  // size it does not trigger a re-render on its own. The first load skips this
  // because the navigation that follows renders anyway.
  if (previous && previous !== columns) {
    renderer.render?.();
  }
  if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    renderer.removeAttribute("animated");
  } else {
    renderer.setAttribute("animated", "");
  }
  return true;
}
