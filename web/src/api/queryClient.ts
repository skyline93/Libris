/** The shared TanStack Query client. */

import { QueryClient } from "@tanstack/react-query";

/** Queries that should not be written to the persisted cache. */
export function shouldPersistQueryKey(key: readonly unknown[]): boolean {
  const name = key[0];
  // Book files live in the Service Worker cache; search hits are short-lived.
  return name !== "file" && name !== "search" && name !== "auth";
}

export const SEVEN_DAYS = 7 * 24 * 60 * 60 * 1000;

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 30_000,
      retry: 1,
      refetchOnWindowFocus: false,
      gcTime: SEVEN_DAYS,
      // Attempt requests even when the browser reports itself offline so the
      // Service Worker can answer from its cache, or fail fast with a clear
      // offline error instead of pausing the query forever.
      networkMode: "always",
    },
    mutations: {
      // Offline-scope writes go through the outbox even when the browser is
      // offline; online-only writes fail fast instead of staying paused.
      networkMode: "always",
    },
  },
});
