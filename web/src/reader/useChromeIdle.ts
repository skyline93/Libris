import { useCallback, useEffect, useRef, useState } from "react";

const IDLE_MS = 2400;
const FOCUSED_HOLD_MS = 1200;

/** Keys that turn pages must not wake the chrome: the controls stay hidden. */
const PAGE_TURN_KEYS = new Set([
  "ArrowLeft",
  "ArrowRight",
  "PageUp",
  "PageDown",
  "Home",
  "End",
  " ",
  "Spacebar",
  "[",
  "]",
]);

/** True for the keys that page the book instead of revealing the controls. */
export function isPageTurnKey(key: string): boolean {
  return PAGE_TURN_KEYS.has(key);
}

export interface ReaderChromeState {
  visible: boolean;
  show: () => void;
  hide: () => void;
  toggle: () => void;
}

/**
 * Floating reader chrome: hides after a pause, wakes on mouse movement,
 * keyboard input or focus, and can be toggled explicitly by tapping the page.
 * Open panels keep it visible. Page-turn keys never wake it.
 */
export function useChromeIdle(blocked: boolean): ReaderChromeState {
  const [visible, setVisible] = useState(true);
  const timeout = useRef<number | null>(null);

  const clearTimer = useCallback(() => {
    if (timeout.current !== null) {
      window.clearTimeout(timeout.current);
      timeout.current = null;
    }
  }, []);

  const focusedInChrome = useCallback(() => {
    const element = document.activeElement;
    return (
      element instanceof HTMLElement &&
      Boolean(
        element.closest(".reader-chrome, .reader__panel, .reader-popover, .ui-menu, .selection"),
      )
    );
  }, []);

  const show = useCallback(() => setVisible(true), []);
  const hide = useCallback(() => {
    clearTimer();
    setVisible(false);
  }, [clearTimer]);
  const toggle = useCallback(() => {
    setVisible((current) => !current);
  }, []);

  useEffect(() => {
    if (blocked) {
      clearTimer();
      setVisible(true);
      return;
    }

    let timer: number | null = null;
    const clear = () => {
      if (timer !== null) {
        window.clearTimeout(timer);
        timer = null;
      }
    };
    const schedule = () => {
      clear();
      timer = window.setTimeout(function tick() {
        if (focusedInChrome()) {
          timer = window.setTimeout(tick, FOCUSED_HOLD_MS);
          return;
        }
        timer = null;
        setVisible(false);
      }, IDLE_MS);
    };
    const activity = (event: Event) => {
      if (event instanceof KeyboardEvent && isPageTurnKey(event.key)) {
        return;
      }
      setVisible(true);
      schedule();
    };

    window.addEventListener("pointermove", activity);
    window.addEventListener("keydown", activity);
    document.addEventListener("focusin", activity);
    if (visible) {
      schedule();
    }

    return () => {
      window.removeEventListener("pointermove", activity);
      window.removeEventListener("keydown", activity);
      document.removeEventListener("focusin", activity);
      clear();
    };
  }, [blocked, clearTimer, focusedInChrome, visible]);

  return { visible: visible || blocked, show, hide, toggle };
}
