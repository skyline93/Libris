/** Taps on the chapter document and on the stage around it. */

const INTERACTIVE = "a, button, input, textarea, select, [contenteditable='true']";

/** Taps in the stage outside the chapter iframe still belong to the page. */
export function watchHostTaps(host: HTMLElement, onTap: () => void): () => void {
  const listener = (event: MouseEvent) => {
    if (event.defaultPrevented) {
      return;
    }
    const target = event.target;
    if (target instanceof Element && target.closest(INTERACTIVE)) {
      return;
    }
    onTap();
  };
  host.addEventListener("click", listener);
  return () => host.removeEventListener("click", listener);
}
