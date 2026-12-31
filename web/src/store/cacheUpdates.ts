/** Optimistic query-cache updates shared by mutations and outbox replay. */

import { queryClient } from "../api/queryClient";
import type {
  Annotation,
  BookDetail,
  BookFilters,
  BookSummary,
  Progress,
  ReadingSession,
  ReadingStats,
  UserSettings,
} from "../api/types";

/** Insert, replace or remove an annotation in a book's cached list. */
export function updateAnnotationsCache(bookId: string, annotation: Annotation) {
  queryClient.setQueryData<Annotation[]>(["annotations", bookId], (old) => {
    const others = (old ?? []).filter((item) => item.id !== annotation.id);
    if (annotation.deleted_at !== null) {
      return others;
    }
    return [...others, annotation].sort((a, b) => a.created_at - b.created_at);
  });
}

/** Replace the cached progress of a book. */
export function setProgressCache(bookId: string, progress: Progress) {
  queryClient.setQueryData<Progress>(["progress", bookId], progress);
}

/** Apply a change to a book in every cached library list and detail. */
export function updateBookCaches(bookId: string, updater: (book: BookSummary) => BookSummary) {
  for (const query of queryClient.getQueryCache().findAll({ queryKey: ["books"] })) {
    if (!Array.isArray(query.state.data)) {
      continue;
    }
    const filters = (query.queryKey[1] ?? {}) as BookFilters;
    queryClient.setQueryData<BookSummary[]>(query.queryKey, (old) => {
      if (!old) {
        return old;
      }
      return old.flatMap((book) => {
        if (book.id !== bookId) {
          return [book];
        }
        const next = updater(book);
        if (filters.status && next.status !== filters.status) {
          return [];
        }
        return [next];
      });
    });
  }
  queryClient.setQueryData<BookDetail>(["book", bookId], (old) => {
    if (!old) {
      return old;
    }
    return { ...old, ...updater(old) };
  });
}

/** Replace the cached user settings. */
export function setSettingsCache(settings: UserSettings) {
  queryClient.setQueryData<UserSettings>(["settings"], settings);
}

/** Add a reading session's seconds to every cached stats range that covers it. */
export function addSessionToStats(session: ReadingSession) {
  for (const query of queryClient.getQueryCache().findAll({ queryKey: ["stats"] })) {
    const [, from, to] = query.queryKey;
    if (typeof from !== "string" || typeof to !== "string") {
      continue;
    }
    if (session.day < from || session.day > to) {
      continue;
    }
    queryClient.setQueryData<ReadingStats>(query.queryKey, (old) => {
      if (!old) {
        return old;
      }
      const hasDay = old.days.some((entry) => entry.day === session.day);
      const days = hasDay
        ? old.days.map((entry) =>
            entry.day === session.day
              ? { ...entry, seconds: entry.seconds + session.seconds }
              : entry,
          )
        : [...old.days, { day: session.day, seconds: session.seconds }].sort((a, b) =>
            a.day.localeCompare(b.day),
          );
      return { days, total_seconds: old.total_seconds + session.seconds };
    });
  }
}
