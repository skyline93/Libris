import "fake-indexeddb/auto";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  ENGINE_VERSION,
  pruneBookSnapshots,
  readBookSnapshot,
  saveBookSnapshot,
} from "./bookSnapshots";
import { getDb } from "./db";

function stubFetch(response: () => Promise<Response>) {
  const fetch = vi.fn(response);
  vi.stubGlobal("fetch", fetch);
  return fetch;
}

describe("snapshot pruning", () => {
  beforeEach(async () => {
    const db = await getDb();
    await db.clear("snapshots");
    vi.unstubAllGlobals();
  });

  it("keeps a snapshot the list is missing but the server still has", async () => {
    await saveBookSnapshot("book-1", "{}");
    stubFetch(async () => new Response("{}", { status: 200 }));

    await pruneBookSnapshots([]);

    expect(await readBookSnapshot("book-1")).toBe("{}");
  });

  it("keeps every snapshot when the server cannot be reached", async () => {
    await saveBookSnapshot("book-2", "{}");
    stubFetch(async () => {
      throw new TypeError("network down");
    });

    await pruneBookSnapshots([]);

    expect(await readBookSnapshot("book-2")).toBe("{}");
  });

  it("forgets a snapshot the server answers 404 for", async () => {
    await saveBookSnapshot("book-3", "{}");
    stubFetch(async () => new Response(null, { status: 404 }));

    await pruneBookSnapshots([]);

    expect(await readBookSnapshot("book-3")).toBeNull();
  });

  it("forgets a snapshot from another engine without asking the server", async () => {
    const db = await getDb();
    await db.put("snapshots", {
      key: "foliate-old:book-4",
      bookId: "book-4",
      engine: "foliate-old",
      data: "{}",
      savedAt: 1,
    });
    await saveBookSnapshot("book-5", "{}");
    const fetch = stubFetch(async () => new Response(null, { status: 404 }));

    await pruneBookSnapshots(["book-5"]);

    expect(await db.get("snapshots", "foliate-old:book-4")).toBeUndefined();
    expect(await readBookSnapshot("book-5")).toBe("{}");
    expect(fetch).not.toHaveBeenCalled();
    expect(ENGINE_VERSION).not.toBe("foliate-old");
  });
});
