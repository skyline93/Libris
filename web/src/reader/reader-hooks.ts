/** Reader hooks shared by ReaderPage. */

import { useEffect, useState } from "react";
import { MIN_TWO_COLUMN_WIDTH, marginInset, type ReaderSettings, resolveColumns } from "./settings";

/** Tracks the browser width and reports the columns that will actually render. */
export function useReaderColumns(settings: ReaderSettings) {
  const [viewportWidth, setViewportWidth] = useState(() => window.innerWidth);

  useEffect(() => {
    const onResize = () => setViewportWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  const stageWidth = Math.max(0, viewportWidth - 2 * marginInset(settings.margins));
  return {
    effectiveColumns: resolveColumns(settings, stageWidth),
    canDouble: stageWidth >= MIN_TWO_COLUMN_WIDTH,
  };
}

/** Keeps the browser/status-bar color in step with the reader theme. */
export function useThemeColor(background: string) {
  useEffect(() => {
    const meta = document.querySelector('meta[name="theme-color"]');
    if (!meta) {
      return;
    }
    const previous = meta.getAttribute("content");
    meta.setAttribute("content", background);
    return () => {
      if (previous !== null) {
        meta.setAttribute("content", previous);
      }
    };
  }, [background]);
}

/**
 * Freeze the opening target once the saved position is known. Progress writes
 * update the query cache; reacting to that would reopen the book mid-read.
 */
export function useOpeningTarget(
  section: string | null,
  progress: { isPending: boolean; data?: { cfi: string } | null },
): string | null | undefined {
  const [target, setTarget] = useState<string | null | undefined>(undefined);

  useEffect(() => {
    if (target !== undefined || progress.isPending) {
      return;
    }
    setTarget(section ?? progress.data?.cfi ?? null);
  }, [target, progress.isPending, progress.data, section]);

  return target;
}

/**
 * Report `active` only after it has stayed true for `delayMs`. A fast open
 * shows nothing at all instead of flashing a loading state.
 */
export function useDelayedFlag(active: boolean, delayMs: number): boolean {
  const [shown, setShown] = useState(false);

  useEffect(() => {
    if (!active) {
      setShown(false);
      return;
    }
    const timer = window.setTimeout(() => setShown(true), delayMs);
    return () => window.clearTimeout(timer);
  }, [active, delayMs]);

  return shown;
}
