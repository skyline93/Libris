/** Sidebar sync label, derived from the queue and the last drain. */

export type SyncStatusKey =
  | "sync.failed"
  | "sync.offline"
  | "sync.offlinePending"
  | "sync.retrying"
  | "sync.syncing"
  | "sync.online";

export interface SyncStatusInput {
  online: boolean;
  pending: number;
  failed: number;
  syncing: boolean;
  /** Earliest scheduled retry among queued operations, if any. */
  nextRetryAt: number | null;
  now: number;
}

export interface SyncStatus {
  key: SyncStatusKey;
  count?: number;
  /** Whole seconds until the next attempt, when waiting on a backoff. */
  retryInSec?: number;
}

/**
 * Pick the label for the current queue.
 *
 * "Syncing" must stay honest: while every queued operation is waiting out a
 * backoff nothing is being sent, so the label says it is retrying and how long
 * the wait is instead.
 */
export function syncStatus(input: SyncStatusInput): SyncStatus {
  const { online, pending, failed, syncing, nextRetryAt, now } = input;
  if (failed > 0) {
    return { key: "sync.failed", count: failed };
  }
  if (!online) {
    return pending > 0 ? { key: "sync.offlinePending", count: pending } : { key: "sync.offline" };
  }
  if (pending > 0) {
    if (!syncing && nextRetryAt !== null && nextRetryAt > now) {
      return {
        key: "sync.retrying",
        count: pending,
        retryInSec: Math.max(1, Math.ceil((nextRetryAt - now) / 1000)),
      };
    }
    return { key: "sync.syncing", count: pending };
  }
  return { key: "sync.online" };
}
