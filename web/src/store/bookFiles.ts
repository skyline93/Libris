/** Device-local copies of book files in the Origin Private File System. */

import { api } from "../api/client";

/**
 * OPFS keeps whole book files on the device, so opening a book is a local
 * read instead of a Service Worker round trip that materialises the whole
 * EPUB as a Blob. When it is unavailable (private mode, old browser, quota)
 * callers fall back to the network path and nothing else changes.
 */

const ROOT = "books";
const INDEX_KEY = "libris.bookFiles";

let root: Promise<FileSystemDirectoryHandle | null> | null = null;
const inflight = new Map<string, Promise<boolean>>();

/** The directory holding local copies, or null when OPFS is unavailable. */
function booksDirectory(): Promise<FileSystemDirectoryHandle | null> {
  root ??= (async () => {
    if (!navigator.storage?.getDirectory) {
      return null;
    }
    try {
      const storage = await navigator.storage.getDirectory();
      return await storage.getDirectoryHandle(ROOT, { create: true });
    } catch {
      return null;
    }
  })();
  return root;
}

/** A file name the engine can recognise as an EPUB. */
function fileName(bookId: string): string {
  return `${bookId}.epub`;
}

function remember(bookId: string): void {
  try {
    const ids = new Set(readIndex());
    if (ids.has(bookId)) {
      return;
    }
    ids.add(bookId);
    localStorage.setItem(INDEX_KEY, JSON.stringify([...ids]));
  } catch {
    // The index only drives cleanup; losing it is harmless.
  }
}

function readIndex(): string[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(INDEX_KEY) ?? "[]");
    return Array.isArray(value) ? value.filter((id): id is string => typeof id === "string") : [];
  } catch {
    return [];
  }
}

/** The local copy of a book, or null when there is none. */
export async function readBookFile(bookId: string): Promise<File | null> {
  const directory = await booksDirectory();
  if (!directory) {
    return null;
  }
  try {
    const handle = await directory.getFileHandle(fileName(bookId));
    return await handle.getFile();
  } catch {
    return null;
  }
}

/** Keep a downloaded book on the device. Best effort; false means "not kept". */
export async function storeBookFile(bookId: string, data: Blob): Promise<boolean> {
  const directory = await booksDirectory();
  if (!directory) {
    return false;
  }
  try {
    const handle = await directory.getFileHandle(fileName(bookId), { create: true });
    const writable = await handle.createWritable();
    await writable.write(data);
    await writable.close();
    remember(bookId);
    return true;
  } catch {
    return false;
  }
}

export async function removeBookFile(bookId: string): Promise<void> {
  const directory = await booksDirectory();
  if (!directory) {
    return;
  }
  try {
    await directory.removeEntry(fileName(bookId));
  } catch {
    // Already gone.
  }
  try {
    localStorage.setItem(INDEX_KEY, JSON.stringify(readIndex().filter((id) => id !== bookId)));
  } catch {
    // The index is advisory.
  }
}

/** The download already running for a book, if any. */
export function pendingBookFile(bookId: string): Promise<boolean> | undefined {
  return inflight.get(bookId);
}

/**
 * Make sure a book is on the device. Safe to call on hover or focus: an
 * existing copy is a no-op and concurrent calls share one download.
 */
export function ensureBookFile(bookId: string): Promise<boolean> {
  const running = inflight.get(bookId);
  if (running) {
    return running;
  }
  const task = (async () => {
    try {
      if (await readBookFile(bookId)) {
        return true;
      }
      const response = await fetch(api.fileUrl(bookId));
      if (!response.ok) {
        return false;
      }
      return await storeBookFile(bookId, await response.blob());
    } catch {
      return false;
    } finally {
      inflight.delete(bookId);
    }
  })();
  inflight.set(bookId, task);
  return task;
}

/**
 * Forget copies of books the server no longer has.
 *
 * `liveIds` comes from the library list, which can be older than the library:
 * a cached or persisted list misses books added since, and while offline it is
 * whatever was last stored. A missing id is therefore only a candidate. The
 * copy is dropped after the server answers `404` for it; any other answer, or
 * no answer at all, keeps the copy.
 */
export async function pruneBookFiles(liveIds: readonly string[]): Promise<void> {
  const live = new Set(liveIds);
  for (const id of readIndex()) {
    if (live.has(id) || !(await serverLacksBook(id))) {
      continue;
    }
    await removeBookFile(id);
  }
}

/** Whether the server answers `404` for a book, the only proof it is gone. */
export async function serverLacksBook(bookId: string): Promise<boolean> {
  try {
    const response = await fetch(`/api/books/${bookId}`, {
      headers: { Accept: "application/json" },
    });
    return response.status === 404;
  } catch {
    return false;
  }
}
