/** Offline-first write operations: optimistic cache update plus outbox. */

import { queryClient } from "../api/queryClient";
import type {
  Annotation,
  BookSummary,
  Progress,
  ProgressUpdate,
  ReadingSession,
  ReadingStatus,
  UserSettings,
} from "../api/types";
import type { ReaderSettings } from "../reader/settings";
import {
  addSessionToStats,
  setProgressCache,
  setSettingsCache,
  updateAnnotationsCache,
  updateBookCaches,
} from "./cacheUpdates";
import { nextTimestamp, serverNow } from "./clock";
import { enqueue } from "./outbox";

function statusAfterProgress(current: ReadingStatus, fraction: number): ReadingStatus {
  if (fraction >= 0.995) {
    return "finished";
  }
  if (current === "finished") {
    return "finished";
  }
  return "reading";
}

/** Save reading progress; coalesces with earlier queued progress updates. */
export function saveProgress(bookId: string, update: Omit<ProgressUpdate, "updated_at">) {
  const updated_at = nextTimestamp();
  const body: ProgressUpdate = { ...update, updated_at };
  const current = queryClient.getQueryData<Progress>(["progress", bookId]);
  const optimistic: Progress = {
    cfi: body.cfi,
    section_href: body.section_href,
    fraction: body.fraction,
    time_spent_sec: (current?.time_spent_sec ?? 0) + Math.max(0, body.time_spent_sec),
    last_opened_at: serverNow(),
    updated_at,
  };
  setProgressCache(bookId, optimistic);
  updateBookCaches(bookId, (book) => ({
    ...book,
    last_opened_at: optimistic.last_opened_at,
    status: statusAfterProgress(book.status, body.fraction),
  }));
  return enqueue({ method: "PUT", path: `/api/books/${bookId}/progress`, body });
}

/** Record a reading session; each session keeps its own client id. */
export function recordReadingSession(session: ReadingSession) {
  addSessionToStats(session);
  return enqueue({ method: "POST", path: "/api/reading-sessions", body: session });
}

/** Create or update an annotation, including delete tombstones. */
export function saveAnnotation(annotation: Annotation) {
  updateAnnotationsCache(annotation.book_id, annotation);
  return enqueue({
    method: "PUT",
    path: `/api/annotations/${annotation.id}`,
    body: annotation,
  });
}

/** Delete an annotation by writing a tombstone. */
export function deleteAnnotation(annotation: Annotation) {
  const stamp = nextTimestamp();
  return saveAnnotation({ ...annotation, deleted_at: stamp, updated_at: stamp });
}

export interface BookPatchInput {
  status?: ReadingStatus;
  title?: string;
  reader_overrides?: Partial<ReaderSettings> | null;
}

/** Change a book's status, title or per-book reader overrides. */
export function patchBook(bookId: string, patch: BookPatchInput) {
  const updated_at = nextTimestamp();
  const body = { ...patch, updated_at };
  updateBookCaches(bookId, (book) => {
    const next: BookSummary = { ...book, updated_at };
    if (patch.status !== undefined) {
      next.status = patch.status;
    }
    if (patch.title !== undefined) {
      const title = patch.title.trim() || book.title;
      next.title = title;
      next.sort_title = title.toLowerCase();
    }
    if (patch.reader_overrides !== undefined) {
      const entries = patch.reader_overrides ? Object.entries(patch.reader_overrides) : [];
      next.reader_overrides = entries.length
        ? (patch.reader_overrides as Record<string, unknown>)
        : null;
    }
    return next;
  });
  return enqueue({ method: "PATCH", path: `/api/books/${bookId}`, body });
}

/** Replace the user settings, keeping the daily goal and reader defaults. */
export function saveUserSettings(next: {
  daily_goal_minutes: number;
  reader: ReaderSettings | null;
}) {
  const updated_at = nextTimestamp();
  const body = { ...next, updated_at };
  setSettingsCache({
    daily_goal_minutes: next.daily_goal_minutes,
    reader: next.reader as unknown as Record<string, unknown> | null,
    updated_at,
  } satisfies UserSettings);
  return enqueue({ method: "PUT", path: "/api/settings", body });
}
