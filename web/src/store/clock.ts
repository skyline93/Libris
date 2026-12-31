/** Server clock calibration and monotonic edit timestamps. */

let offsetMs = 0;
let lastIssued = 0;

/**
 * The server time minus the local clock, measured at the midpoint of a
 * request so network latency does not bias the result.
 */
export function clockOffset(serverTime: number, requestStart: number, responseEnd: number): number {
  const midpoint = Math.round((requestStart + responseEnd) / 2);
  return serverTime - midpoint;
}

/** Use a freshly measured offset. */
export function setClockOffset(offset: number) {
  offsetMs = offset;
}

/** Reset calibration; tests call this between cases. */
export function resetClock() {
  offsetMs = 0;
  lastIssued = 0;
}

/** The current time on the server's clock, in Unix milliseconds. */
export function serverNow(): number {
  return Math.round(Date.now() + offsetMs);
}

/**
 * A strictly increasing timestamp for edits made now.
 *
 * Last-write-wins compares timestamps, and replaying the same write is
 * detected by an equal timestamp, so two edits must never share one even when
 * they happen within the same millisecond.
 */
export function nextTimestamp(): number {
  const now = serverNow();
  lastIssued = Math.max(now, lastIssued + 1);
  return lastIssued;
}

/** Fetch `/api/config` and calibrate the clock against its `server_time`. */
export async function syncClock(): Promise<void> {
  if (typeof fetch !== "function") {
    return;
  }
  try {
    const start = Date.now();
    const response = await fetch("/api/config", { headers: { Accept: "application/json" } });
    if (!response.ok) {
      return;
    }
    const body = (await response.json()) as { server_time?: number };
    if (typeof body.server_time === "number") {
      setClockOffset(clockOffset(body.server_time, start, Date.now()));
    }
  } catch {
    // Offline: keep the last known offset.
  }
}
