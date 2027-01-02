/**
 * One origin for the app.
 *
 * IndexedDB, the service worker and the offline queue are all scoped to an
 * origin, so opening the reader through a second hostname silently creates a
 * second local database and a second queue. The server publishes the origin the
 * browser should use; every other hostname redirects there before the queue
 * starts.
 */

/** Longest wait for `/api/config` before the local origin is kept. */
const CONFIG_TIMEOUT_MS = 5_000;

/**
 * Where to send the browser, or `null` when it already uses the canonical
 * origin (or no canonical origin is configured).
 */
export function canonicalTarget(
  currentOrigin: string,
  canonicalOrigin: string | null | undefined,
  path: string,
): string | null {
  if (!canonicalOrigin) {
    return null;
  }
  let canonical: string;
  try {
    canonical = new URL(canonicalOrigin).origin;
  } catch {
    return null;
  }
  if (canonical === currentOrigin) {
    return null;
  }
  return `${canonical}${path.startsWith("/") ? path : `/${path}`}`;
}

/** Redirect to the canonical origin when the page is open on another host. */
export async function enforceCanonicalOrigin(): Promise<void> {
  if (typeof window === "undefined") {
    return;
  }
  try {
    const signal =
      typeof AbortSignal !== "undefined" && "timeout" in AbortSignal
        ? AbortSignal.timeout(CONFIG_TIMEOUT_MS)
        : undefined;
    const response = await fetch("/api/config", {
      headers: { Accept: "application/json" },
      cache: "no-store",
      signal,
    });
    if (!response.ok) {
      return;
    }
    const body = (await response.json()) as { canonical_origin?: string | null };
    const target = canonicalTarget(
      window.location.origin,
      body.canonical_origin ?? null,
      `${window.location.pathname}${window.location.search}${window.location.hash}`,
    );
    if (target) {
      window.location.replace(target);
    }
  } catch {
    // Unreachable server: keep working on the current origin.
  }
}
