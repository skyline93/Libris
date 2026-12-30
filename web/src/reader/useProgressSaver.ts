import { useCallback, useEffect, useRef } from "react";
import { api } from "../api/client";
import { localDay } from "../lib/date";
import type { RelocateDetail } from "./foliate-types";

interface PendingSave {
  cfi: string;
  fraction: number;
  sectionHref: string | null;
}

/**
 * Debounced progress saving.
 *
 * Relocation events arrive many times per page turn, so writes are coalesced
 * and timed; reading time is added in whole seconds capped at two minutes per
 * save, which keeps a tab left open overnight from inflating the count.
 */
export function useProgressSaver(bookId: string, clockOffsetMs: () => number) {
  const pending = useRef<PendingSave | null>(null);
  const timer = useRef<number | null>(null);
  const lastSavedAt = useRef<number>(Date.now());

  const flush = useCallback(() => {
    const save = pending.current;
    if (!save) {
      return;
    }
    pending.current = null;
    if (timer.current !== null) {
      window.clearTimeout(timer.current);
      timer.current = null;
    }

    const now = Date.now();
    const seconds = Math.min(120, Math.max(0, Math.round((now - lastSavedAt.current) / 1000)));
    lastSavedAt.current = now;

    void api
      .saveProgress(bookId, {
        cfi: save.cfi,
        section_href: save.sectionHref,
        fraction: save.fraction,
        time_spent_sec: seconds,
        updated_at: Math.round(now + clockOffsetMs()),
      })
      .catch((error: unknown) => {
        console.warn("progress save failed", error);
      });

    // Daily statistics count the same reading time; the session id makes a
    // retry harmless.
    if (seconds > 0) {
      void api
        .saveSession({
          id: crypto.randomUUID(),
          book_id: bookId,
          day: localDay(),
          seconds,
        })
        .catch((error: unknown) => {
          console.warn("reading session save failed", error);
        });
    }
  }, [bookId, clockOffsetMs]);

  const record = useCallback(
    (detail: RelocateDetail) => {
      // The engine reports a null fraction before it has measured the book;
      // saving that would overwrite real progress with an unusable record.
      if (!detail.cfi || detail.fraction === null || !Number.isFinite(detail.fraction)) {
        return;
      }
      pending.current = {
        cfi: detail.cfi,
        fraction: detail.fraction,
        sectionHref: detail.tocItem?.href ?? null,
      };
      if (timer.current !== null) {
        window.clearTimeout(timer.current);
      }
      timer.current = window.setTimeout(flush, 800);
    },
    [flush],
  );

  useEffect(() => {
    const onHide = () => flush();
    window.addEventListener("pagehide", onHide);
    document.addEventListener("visibilitychange", onHide);
    return () => {
      window.removeEventListener("pagehide", onHide);
      document.removeEventListener("visibilitychange", onHide);
      flush();
    };
  }, [flush]);

  return { record, flush };
}
