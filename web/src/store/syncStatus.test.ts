import { describe, expect, it } from "vitest";
import { type SyncStatusInput, syncStatus } from "./syncStatus";

function status(overrides: Partial<SyncStatusInput>) {
  return syncStatus({
    online: true,
    pending: 0,
    failed: 0,
    syncing: false,
    nextRetryAt: null,
    now: 1_000_000,
    ...overrides,
  });
}

describe("syncStatus", () => {
  it("reports a settled queue as online", () => {
    expect(status({})).toEqual({ key: "sync.online" });
  });

  it("prioritises failed operations", () => {
    expect(status({ pending: 3, failed: 2 })).toEqual({ key: "sync.failed", count: 2 });
  });

  it("reports offline with and without pending work", () => {
    expect(status({ online: false })).toEqual({ key: "sync.offline" });
    expect(status({ online: false, pending: 4 })).toEqual({
      key: "sync.offlinePending",
      count: 4,
    });
  });

  it("says syncing while a drain is running", () => {
    expect(status({ pending: 2, syncing: true, nextRetryAt: 1_030_000 })).toEqual({
      key: "sync.syncing",
      count: 2,
    });
  });

  it("says retrying with the remaining wait when the queue is in backoff", () => {
    expect(status({ pending: 2, nextRetryAt: 1_030_000 })).toEqual({
      key: "sync.retrying",
      count: 2,
      retryInSec: 30,
    });
    expect(status({ pending: 1, nextRetryAt: 1_000_500 })).toEqual({
      key: "sync.retrying",
      count: 1,
      retryInSec: 1,
    });
  });

  it("says syncing when operations are ready to send", () => {
    expect(status({ pending: 1, nextRetryAt: 999_000 })).toEqual({
      key: "sync.syncing",
      count: 1,
    });
  });
});
