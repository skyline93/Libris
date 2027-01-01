import { type RefObject, useLayoutEffect, useState } from "react";
import { type PopoverPosition, placePopover } from "./popover-placement";
import type { AnchorRect } from "./viewport-rect";

function samePosition(previous: PopoverPosition | null, next: PopoverPosition): boolean {
  return (
    previous !== null &&
    previous.left === next.left &&
    previous.top === next.top &&
    previous.placement === next.placement &&
    previous.arrowX === next.arrowX
  );
}

/**
 * Measure a fixed-position popover and place it against the anchor on screen.
 * Re-measures when the popover resizes (for example opening the note composer)
 * or the viewport changes, so the arrow keeps aiming at the text.
 */
export function usePopoverPosition(
  panel: RefObject<HTMLElement | null>,
  anchor: AnchorRect,
): PopoverPosition | null {
  const [position, setPosition] = useState<PopoverPosition | null>(null);

  useLayoutEffect(() => {
    const element = panel.current;
    if (!element) {
      return;
    }
    let frame: number | null = null;

    const measure = () => {
      const rect = element.getBoundingClientRect();
      if (rect.width === 0 && rect.height === 0) {
        return;
      }
      const next = placePopover(
        anchor,
        { width: rect.width, height: rect.height },
        { width: window.innerWidth, height: window.innerHeight },
      );
      setPosition((previous) => (samePosition(previous, next) ? previous : next));
    };

    const schedule = () => {
      if (frame !== null) {
        return;
      }
      frame = window.requestAnimationFrame(() => {
        frame = null;
        measure();
      });
    };

    measure();
    const observer = new ResizeObserver(schedule);
    observer.observe(element);
    window.addEventListener("resize", schedule);
    window.visualViewport?.addEventListener("resize", schedule);
    return () => {
      if (frame !== null) {
        window.cancelAnimationFrame(frame);
      }
      observer.disconnect();
      window.removeEventListener("resize", schedule);
      window.visualViewport?.removeEventListener("resize", schedule);
    };
  }, [anchor, panel]);

  return position;
}
