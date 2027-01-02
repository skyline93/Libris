import "fake-indexeddb/auto";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { queryClient } from "../api/queryClient";
import type { Annotation, Progress, ProgressUpdate } from "../api/types";
import { resetClock } from "./clock";
import { getDb } from "./db";
import { useNotices } from "./notices";
import {
  discardOp,
  enqueue,
  flushOutbox,
  mergeBody,
  resetOutboxState,
  retryDelay,
  useOutbox,
} from "./outbox";

const fetchMock = vi.fn();

function annotation(overrides: Partial<Annotation> = {}): Annotation {
  return {
    id: "a1",
    book_id: "b1",
    kind: "highlight",
    color: "yellow",
    cfi: "epubcfi(/6/4!/4/2/2,/1:0,/1:10)",
    section_href: "ch1.xhtml",
    fraction: 0.2,
    text: "hello",
    prefix: null,
    suffix: null,
    note: "mine",
    created_at: 1_000,
    updated_at: 2_000,
    deleted_at: null,
    ...overrides,
  };
}

function progressUpdate(cfi: string, seconds: number): ProgressUpdate {
  return {
    cfi,
    section_href: "ch1.xhtml",
    fraction: 0.3,
    time_spent_sec: seconds,
    updated_at: 1_000,
  };
}

describe("outbox helpers", () => {
  it("merges PATCH bodies field by field", () => {
    expect(
      mergeBody(
        "PATCH",
        "/api/books/b1",
        { status: "want", updated_at: 1 },
        { title: "New", updated_at: 2 },
      ),
    ).toEqual({ status: "want", title: "New", updated_at: 2 });
  });

  it("adds reading time when merging progress", () => {
    const merged = mergeBody(
      "PUT",
      "/api/books/b1/progress",
      progressUpdate("old", 12),
      progressUpdate("new", 8),
    ) as ProgressUpdate;
    expect(merged.cfi).toBe("new");
    expect(merged.time_spent_sec).toBe(20);
  });

  it("replaces annotation bodies", () => {
    const older = annotation({ note: "old" });
    const newer = annotation({ note: "new", updated_at: 3_000 });
    expect(mergeBody("PUT", "/api/annotations/a1", older, newer)).toBe(newer);
  });

  it("backs off exponentially up to five minutes", () => {
    expect(retryDelay(1)).toBe(2_000);
    expect(retryDelay(2)).toBe(4_000);
    expect(retryDelay(3)).toBe(8_000);
    expect(retryDelay(20)).toBe(300_000);
  });
});

describe("outbox queue", () => {
  beforeEach(async () => {
    const db = await getDb();
    await db.clear("outbox");
    queryClient.clear();
    resetClock();
    resetOutboxState();
    useNotices.setState({ message: null, id: 0 });
    fetchMock.mockReset();
    vi.stubGlobal("fetch", fetchMock);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("coalesces repeated progress writes into one queued operation", async () => {
    fetchMock.mockRejectedValue(new TypeError("offline"));
    await enqueue({
      method: "PUT",
      path: "/api/books/b1/progress",
      body: progressUpdate("first", 10),
    });
    await flushOutbox();
    await enqueue({
      method: "PUT",
      path: "/api/books/b1/progress",
      body: progressUpdate("second", 20),
    });
    await flushOutbox();

    const ops = await (await getDb()).getAll("outbox");
    expect(ops).toHaveLength(1);
    const body = ops[0]?.body as ProgressUpdate;
    expect(body.cfi).toBe("second");
    expect(body.time_spent_sec).toBe(30);
    expect(useOutbox.getState().ops).toHaveLength(1);
  });

  it("replaces the cache with the server record on 409", async () => {
    const optimistic = annotation({ note: "local edit" });
    queryClient.setQueryData(["annotations", "b1"], [optimistic]);
    const current = annotation({ note: "other device", updated_at: 5_000 });
    fetchMock.mockResolvedValue(
      new Response(
        JSON.stringify({
          error: { code: "stale_write", message: "a newer version was already saved" },
          annotation: current,
        }),
        { status: 409, headers: { "Content-Type": "application/json" } },
      ),
    );

    await enqueue({ method: "PUT", path: "/api/annotations/a1", body: optimistic });
    await flushOutbox();

    expect(await (await getDb()).count("outbox")).toBe(0);
    expect(queryClient.getQueryData<Annotation[]>(["annotations", "b1"])).toEqual([current]);
    expect(useNotices.getState().message).toContain("another device");
  });

  it("stores the server progress returned on success", async () => {
    const saved: Progress = {
      cfi: "epubcfi(/6/4!/4/2)",
      section_href: "ch1.xhtml",
      fraction: 0.3,
      time_spent_sec: 45,
      last_opened_at: 9_000,
      updated_at: 2_000,
    };
    fetchMock.mockResolvedValue(
      new Response(JSON.stringify(saved), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );

    await enqueue({ method: "PUT", path: "/api/books/b1/progress", body: progressUpdate("x", 15) });
    await flushOutbox();

    expect(await (await getDb()).count("outbox")).toBe(0);
    expect(queryClient.getQueryData(["progress", "b1"])).toEqual(saved);
  });

  it("keeps a 4xx failure for the user to retry or discard", async () => {
    fetchMock.mockResolvedValue(
      new Response(
        JSON.stringify({ error: { code: "invalid_annotation", message: "bad colour" } }),
        { status: 400, headers: { "Content-Type": "application/json" } },
      ),
    );

    await enqueue({ method: "PUT", path: "/api/annotations/a1", body: annotation() });
    await flushOutbox();

    const ops = await (await getDb()).getAll("outbox");
    expect(ops).toHaveLength(1);
    expect(ops[0]?.dead).toBe(true);
    expect(ops[0]?.error).toBe("bad colour");

    const seq = ops[0]?.seq;
    expect(seq).toBeDefined();
    if (seq !== undefined) {
      await discardOp(seq);
    }
    expect(await (await getDb()).count("outbox")).toBe(0);
  });

  it("records a network failure and waits before the next automatic attempt", async () => {
    fetchMock.mockRejectedValue(new TypeError("Failed to fetch"));

    await enqueue({ method: "PUT", path: "/api/books/b1/progress", body: progressUpdate("x", 10) });
    await flushOutbox();

    const ops = await (await getDb()).getAll("outbox");
    expect(ops).toHaveLength(1);
    expect(ops[0]?.dead).toBe(false);
    expect(ops[0]?.attempts).toBe(1);
    expect(ops[0]?.error).toBe("Failed to fetch");
    expect(ops[0]?.nextAttemptAt).toBeGreaterThan(Date.now());
    expect(useOutbox.getState().lastError).toBe("Failed to fetch");
    expect(useOutbox.getState().nextRetryAt).toBe(ops[0]?.nextAttemptAt);

    // A normal flush during the backoff sends nothing.
    fetchMock.mockClear();
    await flushOutbox();
    expect(fetchMock).not.toHaveBeenCalled();

    // A forced flush ignores the backoff and clears it.
    fetchMock.mockResolvedValue(
      new Response(JSON.stringify({ ...progressUpdate("x", 0), last_opened_at: 1 }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );
    await flushOutbox({ force: true });

    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(await (await getDb()).count("outbox")).toBe(0);
    expect(useOutbox.getState().lastError).toBeNull();
    expect(useOutbox.getState().nextRetryAt).toBeNull();
  });

  it("treats a timed-out request as a retryable failure", async () => {
    fetchMock.mockImplementation((_path: string, init: RequestInit) => {
      // The replay layer must bound the request with an abort signal.
      expect(init.signal).toBeDefined();
      return Promise.reject(new DOMException("The operation timed out.", "TimeoutError"));
    });

    await enqueue({ method: "PUT", path: "/api/books/b1/progress", body: progressUpdate("x", 10) });
    await flushOutbox();

    const ops = await (await getDb()).getAll("outbox");
    expect(ops[0]?.dead).toBe(false);
    expect(ops[0]?.error).toBe("request timed out");
    expect(ops[0]?.nextAttemptAt).toBeGreaterThan(0);
  });
});
