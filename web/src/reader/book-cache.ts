/** In-process reuse of a parsed book, so returning to it skips the restore. */

import { makeBook } from "foliate-js/view.js";
import type { FoliateBook, FoliateOpenOptions } from "./foliate-types";

type OpenBook = FoliateBook & { sections: unknown[] };

let kept: { key: string; book: OpenBook } | null = null;

/**
 * Parse `file` into a book, or hand back the one kept for `key`. Only the most
 * recently opened book is kept: books are small enough to restore from a
 * snapshot, and holding more would keep their decoder state and object URLs
 * alive for nothing.
 */
export async function openBook(
  key: string,
  file: Blob,
  options: FoliateOpenOptions,
): Promise<OpenBook> {
  if (kept?.key === key) {
    return kept.book;
  }
  kept?.book.destroy?.();
  const book = (await makeBook(file, options)) as OpenBook;
  kept = { key, book };
  return book;
}

/** Drop the kept book, if it is this one. */
export function forgetBook(key: string): void {
  if (kept?.key !== key) {
    return;
  }
  kept.book.destroy?.();
  kept = null;
}
