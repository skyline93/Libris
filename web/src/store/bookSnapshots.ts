/** Parsed-book snapshots, kept per book and engine version. */

import { serverLacksBook } from "./bookFiles";
import { getDb } from "./db";

/**
 * Bump when the engine's parse or snapshot shape changes: snapshots from an
 * older engine are ignored and pruned rather than fed to the new one.
 */
export const ENGINE_VERSION = "foliate-78914ae-1";

function snapshotKey(bookId: string): string {
  return `${ENGINE_VERSION}:${bookId}`;
}

/** The snapshot kept for a book, or null when there is none for this engine. */
export async function readBookSnapshot(bookId: string): Promise<string | null> {
  try {
    const db = await getDb();
    return (await db.get("snapshots", snapshotKey(bookId)))?.data ?? null;
  } catch {
    return null;
  }
}

/** Keep a snapshot for the next open. Best effort; a failure is not fatal. */
export async function saveBookSnapshot(bookId: string, data: string): Promise<void> {
  try {
    const db = await getDb();
    await db.put("snapshots", {
      key: snapshotKey(bookId),
      bookId,
      engine: ENGINE_VERSION,
      data,
      savedAt: Date.now(),
    });
  } catch {
    // The book still opens; it just parses again next time.
  }
}

/**
 * Drop snapshots for older engines and for books the server no longer has.
 *
 * As with local files, a book missing from `liveIds` is only a candidate: the
 * list can be older than the library, so the server has to answer `404`.
 */
export async function pruneBookSnapshots(liveIds: readonly string[]): Promise<void> {
  try {
    const db = await getDb();
    const live = new Set(liveIds);
    const keys = await db.getAllKeys("snapshots");
    for (const key of keys) {
      const [engine, bookId] = key.split(":");
      if (engine !== ENGINE_VERSION) {
        await db.delete("snapshots", key);
        continue;
      }
      if (!bookId || (!live.has(bookId) && (await serverLacksBook(bookId)))) {
        await db.delete("snapshots", key);
      }
    }
  } catch {
    // Pruning is housekeeping.
  }
}
