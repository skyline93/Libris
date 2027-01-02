/**
 * Offline write queue: every write is applied to the query cache first and
 * replayed in order once the server is reachable again.
 */

import { create } from "zustand";
import { queryClient } from "../api/queryClient";
import { syncClock } from "./clock";
import { getDb } from "./db";
import { canMerge, mergeBody, type OutboxOp } from "./outboxFormat";
import { sendOp } from "./outboxReplay";

export type { OutboxMethod, OutboxOp } from "./outboxFormat";
export { describeOp, mergeBody, retryDelay } from "./outboxFormat";

export interface OutboxState {
  online: boolean;
  ops: OutboxOp[];
  /** A drain is currently sending operations. */
  syncing: boolean;
  /** Earliest moment a queued operation may be retried, when it is waiting. */
  nextRetryAt: number | null;
  /** Message from the last failed attempt of a still-queued operation. */
  lastError: string | null;
}

export const useOutbox = create<OutboxState>(() => ({
  online: typeof navigator === "undefined" ? true : navigator.onLine !== false,
  ops: [],
  syncing: false,
  nextRetryAt: null,
  lastError: null,
}));

function isOnline(): boolean {
  return typeof navigator === "undefined" || navigator.onLine !== false;
}

/** Add a write to the queue, merging it into an earlier write when possible. */
export async function enqueue(op: Pick<OutboxOp, "method" | "path" | "body">): Promise<void> {
  const db = await getDb();
  const tx = db.transaction("outbox", "readwrite");
  const ops = await tx.store.getAll();
  const existing = ops
    .filter(
      (item) => item.method === op.method && item.path === op.path && canMerge(op.method, op.path),
    )
    .sort((a, b) => (b.seq ?? 0) - (a.seq ?? 0))[0];

  if (existing?.seq !== undefined) {
    const merged = existing.dead ? op.body : mergeBody(op.method, op.path, existing.body, op.body);
    await tx.store.put({
      ...existing,
      body: merged,
      attempts: 0,
      nextAttemptAt: 0,
      dead: false,
      error: null,
      createdAt: Date.now(),
    });
  } else {
    await tx.store.add({
      method: op.method,
      path: op.path,
      body: op.body,
      attempts: 0,
      nextAttemptAt: 0,
      dead: false,
      createdAt: Date.now(),
      error: null,
    });
  }
  await tx.done;
  await refreshOutboxState();
  void flushOutbox();
}

async function refreshOutboxState(): Promise<void> {
  const db = await getDb();
  const ops = await db.getAll("outbox");
  ops.sort((a, b) => (a.seq ?? 0) - (b.seq ?? 0));
  const now = Date.now();
  const live = ops.filter((op) => !op.dead);
  let nextRetryAt: number | null = null;
  for (const op of live) {
    if (op.nextAttemptAt > now && (nextRetryAt === null || op.nextAttemptAt < nextRetryAt)) {
      nextRetryAt = op.nextAttemptAt;
    }
  }
  const lastError = live.find((op) => op.attempts > 0 && op.error)?.error ?? null;
  useOutbox.setState({ ops, online: isOnline(), nextRetryAt, lastError });
}

/** Clear retry backoff so a drain attempts every queued operation now. */
async function clearBackoff(): Promise<void> {
  const db = await getDb();
  const ops = await db.getAll("outbox");
  for (const op of ops) {
    if (!op.dead && op.seq !== undefined) {
      await db.put("outbox", { ...op, attempts: 0, nextAttemptAt: 0, error: null });
    }
  }
}

async function drain(): Promise<void> {
  useOutbox.setState({ syncing: true });
  let processed = false;
  try {
    for (;;) {
      if (!isOnline()) {
        break;
      }
      const db = await getDb();
      const ops = await db.getAll("outbox");
      ops.sort((a, b) => (a.seq ?? 0) - (b.seq ?? 0));
      const now = Date.now();
      const op = ops.find((item) => !item.dead && item.nextAttemptAt <= now);
      if (!op) {
        break;
      }
      const result = await sendOp(op);
      if (result === "stop") {
        break;
      }
      processed = true;
    }
  } finally {
    await refreshOutboxState();
    useOutbox.setState({ syncing: false });
  }

  const live = useOutbox.getState().ops.filter((op) => !op.dead);
  if (processed && live.length === 0) {
    for (const key of ["books", "book", "progress", "annotations", "settings", "stats"]) {
      void queryClient.invalidateQueries({ queryKey: [key] });
    }
  }
}

let flushing: Promise<void> | null = null;

export interface FlushOptions {
  /** Ignore retry backoff, as the manual "Sync Now" action does. */
  force?: boolean;
}

/**
 * Replay queued writes serially, guarded by a Web Lock across tabs.
 *
 * A forced flush clears the backoff first, so it sends immediately even when a
 * previous failure scheduled a retry minutes in the future. Backoff is cleared
 * before the drain rather than bypassed inside it, so a failing operation is
 * attempted once per call instead of looping.
 */
export function flushOutbox(options: FlushOptions = {}): Promise<void> {
  const force = options.force === true;
  if (flushing) {
    if (!force) {
      return flushing;
    }
    // Queue one forced pass after the drain that is already running.
    return flushing.then(() => flushOutbox({ force: true }));
  }
  flushing = (async () => {
    try {
      const run = async () => {
        if (force) {
          await clearBackoff();
        }
        await drain();
      };
      if (typeof navigator !== "undefined" && navigator.locks) {
        await navigator.locks.request("libris-outbox", run);
      } else {
        await run();
      }
    } finally {
      flushing = null;
    }
  })();
  return flushing;
}

/** Retry a failed write. */
export async function retryOp(seq: number): Promise<void> {
  const db = await getDb();
  const op = await db.get("outbox", seq);
  if (!op) {
    return;
  }
  await db.put("outbox", { ...op, dead: false, attempts: 0, nextAttemptAt: 0, error: null });
  await refreshOutboxState();
  await flushOutbox();
}

/** Throw away a failed write. */
export async function discardOp(seq: number): Promise<void> {
  const db = await getDb();
  await db.delete("outbox", seq);
  await refreshOutboxState();
}

/** Start the replay triggers: startup, online, visibility and a 5 s timer. */
export function startOutbox(): () => void {
  if (typeof window === "undefined") {
    return () => {};
  }
  const updateOnline = () => {
    useOutbox.setState({ online: isOnline() });
  };
  updateOnline();

  const onOnline = () => {
    updateOnline();
    void syncClock();
    void flushOutbox();
  };
  const onOffline = () => updateOnline();
  const onVisible = () => {
    if (document.visibilityState === "visible") {
      updateOnline();
      void flushOutbox();
    }
  };
  window.addEventListener("online", onOnline);
  window.addEventListener("offline", onOffline);
  document.addEventListener("visibilitychange", onVisible);
  const timer = window.setInterval(() => {
    if (isOnline() && useOutbox.getState().ops.some((op) => !op.dead)) {
      void flushOutbox();
    }
  }, 5_000);

  void refreshOutboxState();
  void flushOutbox();

  return () => {
    window.removeEventListener("online", onOnline);
    window.removeEventListener("offline", onOffline);
    document.removeEventListener("visibilitychange", onVisible);
    window.clearInterval(timer);
  };
}

/** Exposed for tests: reset the in-memory state. */
export function resetOutboxState() {
  useOutbox.setState({
    ops: [],
    online: true,
    syncing: false,
    nextRetryAt: null,
    lastError: null,
  });
}
