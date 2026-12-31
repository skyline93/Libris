/** Pinned offline books: device-local list plus the `libris-pinned` cache. */

import { create } from "zustand";
import { api } from "../api/client";
import { getDb, type PinRecord } from "./db";

export const PINNED_CACHE = "libris-pinned";
export const MEDIA_CACHE = "libris-media";

interface PinsState {
  pins: Record<string, PinRecord>;
  loaded: boolean;
}

export const usePinsStore = create<PinsState>(() => ({ pins: {}, loaded: false }));

export function useIsPinned(bookId: string | undefined): boolean {
  return usePinsStore((state) => (bookId ? Boolean(state.pins[bookId]) : false));
}

export async function refreshPins(): Promise<void> {
  try {
    const db = await getDb();
    const records = await db.getAll("pins");
    const pins: Record<string, PinRecord> = {};
    for (const record of records) {
      pins[record.bookId] = record;
    }
    usePinsStore.setState({ pins, loaded: true });
  } catch {
    usePinsStore.setState({ loaded: true });
  }
}

export async function loadPins(): Promise<void> {
  await refreshPins();
}

/** Ask the browser not to evict this site's storage under pressure. */
export function requestPersistentStorage(): void {
  if (typeof navigator !== "undefined" && navigator.storage?.persist) {
    void navigator.storage.persist().catch(() => undefined);
  }
}

function isQuotaError(error: unknown): boolean {
  return (
    error instanceof DOMException &&
    (error.name === "QuotaExceededError" || error.name === "NS_ERROR_DOM_QUOTA_REACHED")
  );
}

function absolute(url: string): string {
  return new URL(url, window.location.origin).href;
}

/** Pin a book's file and cover for offline reading. */
export async function pinBook(book: {
  id: string;
  cover_ext: string | null;
  file_size?: number;
}): Promise<void> {
  const cache = await caches.open(PINNED_CACHE);
  const fileUrl = api.fileUrl(book.id);
  const coverUrl = book.cover_ext ? api.coverUrl(book.id) : null;
  const urls = coverUrl ? [fileUrl, coverUrl] : [fileUrl];
  const added: string[] = [];
  let size = book.file_size ?? 0;

  try {
    for (const url of urls) {
      // The header tells the Service Worker not to also put the file in the
      // automatic cache; a pinned book lives only in `libris-pinned`.
      const response = await fetch(url, { headers: { "X-Libris-Pin": "1" } });
      if (!response.ok) {
        if (response.status === 503 || response.headers.get("X-Libris-Offline") === "1") {
          throw new Error("This book isn’t cached yet. Connect to the internet to pin it.");
        }
        throw new Error("Couldn’t download this book to pin it.");
      }
      const copy = response.clone();
      if (url === fileUrl && size === 0) {
        size = (await copy.clone().blob()).size;
      }
      const key = absolute(url);
      await cache.put(key, copy);
      added.push(key);
    }
  } catch (error) {
    for (const key of added) {
      await cache.delete(key).catch(() => undefined);
    }
    if (isQuotaError(error)) {
      throw new Error("Not enough storage to pin this book.");
    }
    throw error instanceof Error ? error : new Error("Couldn’t pin this book.");
  }

  const db = await getDb();
  await db.put("pins", {
    bookId: book.id,
    size,
    coverExt: book.cover_ext,
    pinnedAt: Date.now(),
  });
  await refreshPins();
}

/** Remove a book's pinned file and cover. */
export async function unpinBook(bookId: string): Promise<void> {
  if (await caches.has(PINNED_CACHE)) {
    const cache = await caches.open(PINNED_CACHE);
    const prefix = `/api/books/${bookId}/`;
    for (const request of await cache.keys()) {
      if (new URL(request.url).pathname.startsWith(prefix)) {
        await cache.delete(request);
      }
    }
  }
  const db = await getDb();
  await db.delete("pins", bookId);
  await refreshPins();
}

/** Unpin every book on this device. */
export async function unpinAll(): Promise<void> {
  await caches.delete(PINNED_CACHE);
  const db = await getDb();
  await db.clear("pins");
  await refreshPins();
}

/** Drop the automatic cache of opened books and covers. */
export async function clearAutoCache(): Promise<void> {
  await caches.delete(MEDIA_CACHE);
}

/** Remove pins whose book no longer exists on the server. */
export async function reconcilePins(bookIds: string[]): Promise<void> {
  const db = await getDb();
  const records = await db.getAll("pins");
  const live = new Set(bookIds);
  for (const record of records) {
    if (!live.has(record.bookId)) {
      await unpinBook(record.bookId);
    }
  }
}

export interface OfflineStorageInfo {
  pinnedCount: number;
  pinnedBytes: number;
  autoBytes: number;
  persisted: boolean | null;
}

async function cacheBytes(name: string): Promise<number> {
  if (!(await caches.has(name))) {
    return 0;
  }
  const cache = await caches.open(name);
  let total = 0;
  for (const request of await cache.keys()) {
    const response = await cache.match(request);
    if (!response) {
      continue;
    }
    const header = Number(response.headers.get("Content-Length"));
    if (Number.isFinite(header) && header > 0) {
      total += header;
    } else {
      total += (await response.blob()).size;
    }
  }
  return total;
}

/** Storage figures shown in the settings page. */
export async function getOfflineStorageInfo(): Promise<OfflineStorageInfo> {
  const db = await getDb();
  const pins = await db.getAll("pins");
  const pinnedBytes = pins.reduce((sum, pin) => sum + pin.size, 0);
  let persisted: boolean | null = null;
  if (typeof navigator !== "undefined" && navigator.storage?.persisted) {
    persisted = await navigator.storage.persisted().catch(() => null);
  }
  return {
    pinnedCount: pins.length,
    pinnedBytes,
    autoBytes: await cacheBytes(MEDIA_CACHE),
    persisted,
  };
}
