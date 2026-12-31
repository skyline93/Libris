import { type RefObject, useEffect } from "react";

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), textarea:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** Focus a modal panel, keep Tab inside it and close on Escape. */
export function usePanelDialog(
  panel: RefObject<HTMLElement | null>,
  onClose: () => void,
  { delay = 0 }: { delay?: number } = {},
) {
  useEffect(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const element = panel.current;
    element?.focus();
    // Radix menus restore focus to their trigger after closing; take it back.
    const focusTimer = delay > 0 ? window.setTimeout(() => panel.current?.focus(), delay) : null;

    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        return;
      }
      if (event.key !== "Tab" || !element) {
        return;
      }
      const items = Array.from(element.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
        (item) => item.offsetParent !== null,
      );
      if (items.length === 0) {
        event.preventDefault();
        element.focus();
        return;
      }
      const first = items[0];
      const last = items[items.length - 1];
      if (
        event.shiftKey &&
        (document.activeElement === first || document.activeElement === element)
      ) {
        event.preventDefault();
        last?.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first?.focus();
      }
    };

    window.addEventListener("keydown", onKey, true);
    return () => {
      if (focusTimer !== null) {
        window.clearTimeout(focusTimer);
      }
      window.removeEventListener("keydown", onKey, true);
      previous?.focus();
    };
  }, [delay, onClose, panel]);
}
