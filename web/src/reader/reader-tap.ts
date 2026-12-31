/** Shared page-tap zones for the chapter document and its surrounding stage. */

export type TapZone = "left" | "center" | "right";

export function tapZoneAt(clientX: number): TapZone {
  const third = window.innerWidth / 3;
  if (clientX < third) {
    return "left";
  }
  if (clientX > third * 2) {
    return "right";
  }
  return "center";
}

const INTERACTIVE = "a, button, input, textarea, select, [contenteditable='true']";

/** Taps in the stage outside the chapter iframe still belong to the page. */
export function watchHostTaps(host: HTMLElement, onTap: (zone: TapZone) => void): () => void {
  const listener = (event: MouseEvent) => {
    if (event.defaultPrevented) {
      return;
    }
    const target = event.target;
    if (target instanceof Element && target.closest(INTERACTIVE)) {
      return;
    }
    onTap(tapZoneAt(event.clientX));
  };
  host.addEventListener("click", listener);
  return () => host.removeEventListener("click", listener);
}
