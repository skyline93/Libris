import { beforeEach, describe, expect, it } from "vitest";
import { clockOffset, nextTimestamp, resetClock, serverNow, setClockOffset } from "./clock";

describe("clock calibration", () => {
  beforeEach(() => resetClock());

  it("uses the midpoint of the request to estimate the offset", () => {
    // Server clock is 5000 ms ahead; request took 200 ms.
    expect(clockOffset(10_500, 1_000, 1_200)).toBe(9_400);
  });

  it("applies the offset to the server time", () => {
    const before = Date.now();
    setClockOffset(60_000);
    const now = serverNow();
    expect(now).toBeGreaterThanOrEqual(before + 60_000);
    expect(now).toBeLessThanOrEqual(Date.now() + 60_000);
  });

  it("never issues the same timestamp twice", () => {
    setClockOffset(0);
    const first = nextTimestamp();
    const second = nextTimestamp();
    const third = nextTimestamp();
    expect(second).toBeGreaterThan(first);
    expect(third).toBeGreaterThan(second);
  });
});
