import { useEffect, useState } from "react";

const IDLE_MS = 2400;
const FOCUSED_HOLD_MS = 1200;

/**
 * Hides the reader chrome after a pause. Moving the pointer, pressing a key
 * or focusing the chrome brings it back; open panels keep it visible.
 */
export function useChromeIdle(blocked: boolean): boolean {
  const [visible, setVisible] = useState(true);

  useEffect(() => {
    if (blocked) {
      setVisible(true);
      return;
    }

    let timeout: number | null = null;

    const focusedInChrome = () => {
      const element = document.activeElement;
      return (
        element instanceof HTMLElement &&
        Boolean(
          element.closest(
            ".reader__bar, .reader__footer, .reader__panel, .reader-popover, .selection",
          ),
        )
      );
    };

    const hide = () => {
      if (focusedInChrome()) {
        timeout = window.setTimeout(hide, FOCUSED_HOLD_MS);
        return;
      }
      setVisible(false);
    };

    const schedule = () => {
      if (timeout !== null) {
        window.clearTimeout(timeout);
      }
      timeout = window.setTimeout(hide, IDLE_MS);
    };

    const show = () => {
      setVisible(true);
      schedule();
    };

    window.addEventListener("pointermove", show);
    window.addEventListener("keydown", show);
    document.addEventListener("focusin", show);
    schedule();

    return () => {
      window.removeEventListener("pointermove", show);
      window.removeEventListener("keydown", show);
      document.removeEventListener("focusin", show);
      if (timeout !== null) {
        window.clearTimeout(timeout);
      }
    };
  }, [blocked]);

  return visible || blocked;
}
