/// <reference lib="webworker" />

/**
 * Service Worker: precaches the application shell and owns the two media
 * caches. Pinned books live in `libris-pinned`; opened books and covers are
 * written to `libris-media`, which keeps only the most recent entries.
 */

import {
  cleanupOutdatedCaches,
  createHandlerBoundToURL,
  precacheAndRoute,
} from "workbox-precaching";
import { NavigationRoute, registerRoute } from "workbox-routing";

interface PrecacheEntry {
  url: string;
  revision: string | null;
}

declare const self: ServiceWorkerGlobalScope & {
  __WB_MANIFEST: PrecacheEntry[];
};

precacheAndRoute(self.__WB_MANIFEST);
cleanupOutdatedCaches();
void self.skipWaiting();
self.addEventListener("activate", (event) => {
  event.waitUntil(self.clients.claim());
});

registerRoute(
  new NavigationRoute(createHandlerBoundToURL("index.html"), {
    denylist: [/^\/api\//],
  }),
);

const PINNED_CACHE = "libris-pinned";
const MEDIA_CACHE = "libris-media";
const MEDIA_PATH = /^\/api\/books\/[^/]+\/(file|cover)$/;
const MAX_AUTO_FILES = 30;
const MAX_AUTO_COVERS = 60;

function isFileRequest(url: string): boolean {
  return new URL(url).pathname.endsWith("/file");
}

async function prune(cache: Cache): Promise<void> {
  const keys = await cache.keys();
  const files = keys.filter((key) => isFileRequest(key.url));
  const covers = keys.filter((key) => !isFileRequest(key.url));
  for (const key of files.slice(0, Math.max(0, files.length - MAX_AUTO_FILES))) {
    await cache.delete(key);
  }
  for (const key of covers.slice(0, Math.max(0, covers.length - MAX_AUTO_COVERS))) {
    await cache.delete(key);
  }
}

async function cacheAuto(request: Request, response: Response): Promise<void> {
  const cache = await caches.open(MEDIA_CACHE);
  try {
    await cache.put(request, response);
    await prune(cache);
  } catch {
    // Quota exceeded: drop the oldest entries and try once more.
    try {
      const keys = await cache.keys();
      const drop = keys.slice(0, Math.max(1, Math.ceil(keys.length / 4)));
      for (const key of drop) {
        await cache.delete(key);
      }
      await cache.put(request, response);
      await prune(cache);
    } catch {
      // Leave the entry uncached; the response still reaches the page.
    }
  }
}

async function touch(cache: Cache, request: Request, response: Response): Promise<Response> {
  const pathname = new URL(request.url).pathname;
  const keys = await cache.keys();
  const key = keys.find((candidate) => new URL(candidate.url).pathname === pathname);
  if (!key) {
    return response;
  }
  try {
    await cache.delete(key);
    await cache.put(key, response.clone());
  } catch {
    // A failed refresh only affects eviction order.
  }
  return response;
}

async function handleMedia(request: Request): Promise<Response> {
  const pinned = await caches.open(PINNED_CACHE);
  const hitPinned = await pinned.match(request, { ignoreSearch: true });
  if (hitPinned) {
    return hitPinned;
  }

  const media = await caches.open(MEDIA_CACHE);
  const hitMedia = await media.match(request, { ignoreSearch: true });
  if (hitMedia) {
    return touch(media, request, hitMedia);
  }

  const pinnedOnly = request.headers.get("X-Libris-Pin") === "1";
  try {
    const response = await fetch(request);
    if (response.ok && response.status === 200 && !pinnedOnly) {
      await cacheAuto(request, response.clone());
    }
    return response;
  } catch {
    return new Response(
      JSON.stringify({
        error: { code: "offline_uncached", message: "This book isn’t available offline" },
      }),
      {
        status: 503,
        headers: { "Content-Type": "application/json", "X-Libris-Offline": "1" },
      },
    );
  }
}

registerRoute(
  ({ request, url }) => request.method === "GET" && MEDIA_PATH.test(url.pathname),
  ({ request }) => handleMedia(request),
);
