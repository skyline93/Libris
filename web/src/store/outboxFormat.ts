/** Pure helpers and shapes for the offline write queue. */

export type OutboxMethod = "PUT" | "PATCH" | "POST";

export interface OutboxOp {
  /** Auto-incrementing key; keeps replay in FIFO order. */
  seq?: number;
  method: OutboxMethod;
  path: string;
  body: unknown;
  attempts: number;
  /** Local time before which the op should not be retried, in Unix ms. */
  nextAttemptAt: number;
  /** A 4xx failure the user has to retry or discard. */
  dead: boolean;
  /** When the op was queued, in Unix milliseconds. */
  createdAt: number;
  /** Last failure message, when an attempt failed. */
  error: string | null;
}

export function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

const PROGRESS_PATH = /^\/api\/books\/[^/]+\/progress$/;

/**
 * Combine a new write with a queued write for the same path.
 *
 * PATCH bodies merge field by field; progress writes keep the latest position
 * and add their reading time; other PUT bodies replace the earlier write.
 */
export function mergeBody(
  method: OutboxMethod,
  path: string,
  existing: unknown,
  incoming: unknown,
): unknown {
  if (method === "PATCH" && isObject(existing) && isObject(incoming)) {
    return { ...existing, ...incoming };
  }
  if (method === "PUT" && PROGRESS_PATH.test(path) && isObject(existing) && isObject(incoming)) {
    const earlier = typeof existing.time_spent_sec === "number" ? existing.time_spent_sec : 0;
    const later = typeof incoming.time_spent_sec === "number" ? incoming.time_spent_sec : 0;
    return { ...incoming, time_spent_sec: Math.max(0, earlier) + Math.max(0, later) };
  }
  return incoming;
}

/** Reading sessions are independent POSTs and are never coalesced. */
export function canMerge(method: OutboxMethod, path: string): boolean {
  return method !== "POST" && !path.startsWith("/api/reading-sessions");
}

/** Delay before the next attempt after `attempts` failures. */
export function retryDelay(attempts: number): number {
  const exponent = Math.max(0, Math.min(attempts - 1, 8));
  return Math.min(2000 * 2 ** exponent, 5 * 60 * 1000);
}

/** A short human description of a queued write. */
export function describeOp(op: OutboxOp): string {
  if (op.path === "/api/settings") {
    return "Settings";
  }
  if (op.path === "/api/reading-sessions") {
    return "Reading time";
  }
  if (op.path.endsWith("/progress")) {
    return "Reading progress";
  }
  if (op.path.startsWith("/api/annotations/")) {
    if (isObject(op.body) && op.body.deleted_at !== null) {
      return "Delete annotation";
    }
    return isObject(op.body) && op.body.kind === "bookmark" ? "Bookmark" : "Highlight";
  }
  if (/^\/api\/books\/[^/]+$/.test(op.path)) {
    return "Book update";
  }
  return `${op.method} ${op.path}`;
}
