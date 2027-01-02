import type { FoliateView } from "./foliate-types";
import { marginWidth, type ReaderSettings, readerCss, resolveColumns } from "./settings";

export function applyStyles(view: FoliateView, settings: ReaderSettings) {
  view.renderer?.setStyles?.(readerCss(settings));
}

/** Set an attribute only when its value actually changes. */
function setAttributeIfChanged(
  renderer: NonNullable<FoliateView["renderer"]>,
  name: string,
  value: string,
): boolean {
  if (renderer.getAttribute(name) === value) {
    return false;
  }
  renderer.setAttribute(name, value);
  return true;
}

/**
 * Apply the reader's layout, before or after the renderer loads a document.
 *
 * Opening a book applies this before the first navigation: setting the
 * attributes afterwards would paginate the whole chapter a second time.
 * Every attribute write is idempotent: a pass with unchanged settings writes
 * nothing, so it cannot trigger another render/relocate cycle. `max-inline-size`
 * already re-renders the paginator when it changes; the column count only swaps
 * a CSS variable, so it needs an explicit render when it changes by itself.
 *
 * Returns whether anything was written or rendered, so a caller that already
 * navigated knows its anchor may have moved.
 */
export function applyLayout(view: FoliateView, settings: ReaderSettings): boolean {
  const renderer = view.renderer;
  if (!renderer) {
    return false;
  }
  const columns = String(resolveColumns(settings, view.clientWidth));
  // The paginator leaves all vertical space to its margins by default, which
  // collapses the page into a short band. The reader draws its own insets, so
  // the margin stays at zero and the columns fill the full stage height.
  let changed = setAttributeIfChanged(renderer, "margin", "0");
  changed = setAttributeIfChanged(renderer, "max-block-size", "100%") || changed;
  const columnsChanged = setAttributeIfChanged(renderer, "max-column-count", columns);
  const inlineChanged = setAttributeIfChanged(
    renderer,
    "max-inline-size",
    `${marginWidth(settings.margins)}px`,
  );
  if (columnsChanged && !inlineChanged) {
    renderer.render?.();
  }
  changed = changed || columnsChanged || inlineChanged;
  if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    if (renderer.hasAttribute("animated")) {
      renderer.removeAttribute("animated");
      changed = true;
    }
  } else if (!renderer.hasAttribute("animated")) {
    renderer.setAttribute("animated", "");
    changed = true;
  }
  return changed;
}
