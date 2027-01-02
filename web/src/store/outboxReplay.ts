/** Sending one queued write and folding the server's answer into the cache. */

import { queryClient } from "../api/queryClient";
import type { Annotation, BookSummary, Progress, UserSettings } from "../api/types";
import i18n from "../i18n";
import {
  setProgressCache,
  setSettingsCache,
  updateAnnotationsCache,
  updateBookCaches,
} from "./cacheUpdates";
import { getDb } from "./db";
import { pushNotice } from "./notices";
import { isObject, type OutboxOp, retryDelay } from "./outboxFormat";

function applyAnnotation(body: unknown) {
  if (isObject(body) && typeof body.book_id === "string") {
    updateAnnotationsCache(body.book_id, body as unknown as Annotation);
  }
}

/** Write a server record returned by a successful or stale write into the cache. */
export function applyRecord(op: OutboxOp, body: unknown) {
  if (op.path === "/api/settings") {
    if (isObject(body)) {
      setSettingsCache(body as unknown as UserSettings);
    }
    return;
  }
  if (op.path === "/api/reading-sessions") {
    void queryClient.invalidateQueries({ queryKey: ["stats"] });
    return;
  }
  if (/^\/api\/annotations\/[^/]+$/.test(op.path)) {
    applyAnnotation(body);
    return;
  }
  const progress = op.path.match(/^\/api\/books\/([^/]+)\/progress$/);
  if (progress?.[1]) {
    if (isObject(body)) {
      setProgressCache(progress[1], body as unknown as Progress);
    }
    return;
  }
  const book = op.path.match(/^\/api\/books\/([^/]+)$/);
  if (book?.[1] && isObject(body)) {
    const record = body as unknown as BookSummary;
    updateBookCaches(book[1], () => record);
  }
}

/** Fold a 409 response's current record into the cache. */
export function applyConflict(op: OutboxOp, body: unknown) {
  if (!isObject(body)) {
    return;
  }
  if (op.path === "/api/settings") {
    applyRecord(op, body.settings);
  } else if (op.path.startsWith("/api/annotations/")) {
    applyRecord(op, body.annotation);
  } else if (op.path.endsWith("/progress")) {
    applyRecord(op, body.progress);
  } else if (/^\/api\/books\/[^/]+$/.test(op.path)) {
    applyRecord(op, body.book);
  }
}

export type SendResult = "removed" | "kept" | "stop";

/** Upper bound for one replay request; a hung socket must not wedge the queue. */
export const OUTBOX_TIMEOUT_MS = 20_000;

function failureMessage(error: unknown): string {
  if (
    error instanceof DOMException &&
    (error.name === "TimeoutError" || error.name === "AbortError")
  ) {
    return "request timed out";
  }
  if (error instanceof Error && error.message) {
    return error.message;
  }
  return "network request failed";
}

async function scheduleRetry(op: OutboxOp, message: string): Promise<SendResult> {
  const attempts = op.attempts + 1;
  const db = await getDb();
  await db.put("outbox", {
    ...op,
    attempts,
    nextAttemptAt: Date.now() + retryDelay(attempts),
    error: message,
  });
  return "stop";
}

/** Send one operation and update the queue and cache from the response. */
export async function sendOp(op: OutboxOp): Promise<SendResult> {
  const headers: Record<string, string> = {
    Accept: "application/json",
    "X-Libris-Request": "1",
    "X-Libris-Api": "1",
  };
  if (op.body !== undefined) {
    headers["Content-Type"] = "application/json";
  }

  let response: Response;
  try {
    const signal =
      typeof AbortSignal !== "undefined" && "timeout" in AbortSignal
        ? AbortSignal.timeout(OUTBOX_TIMEOUT_MS)
        : undefined;
    response = await fetch(op.path, {
      method: op.method,
      headers,
      body: op.body === undefined ? undefined : JSON.stringify(op.body),
      signal,
    });
  } catch (error) {
    return scheduleRetry(op, failureMessage(error));
  }

  const db = await getDb();
  if (response.ok) {
    const body = response.status === 204 ? null : await response.json().catch(() => null);
    applyRecord(op, body);
    if (op.seq !== undefined) {
      await db.delete("outbox", op.seq);
    }
    return "removed";
  }

  if (response.status === 409) {
    const body = await response.json().catch(() => null);
    applyConflict(op, body);
    if (op.seq !== undefined) {
      await db.delete("outbox", op.seq);
    }
    pushNotice(i18n.t("sync.staleNotice"));
    return "removed";
  }

  if (
    response.status >= 400 &&
    response.status < 500 &&
    response.status !== 408 &&
    response.status !== 429
  ) {
    const body = (await response.json().catch(() => null)) as {
      error?: { message?: string };
    } | null;
    const message = body?.error?.message ?? response.statusText ?? "Request failed";
    if (op.seq !== undefined) {
      await db.put("outbox", { ...op, dead: true, attempts: op.attempts + 1, error: message });
    }
    return "kept";
  }

  return scheduleRetry(op, `HTTP ${response.status}`);
}
