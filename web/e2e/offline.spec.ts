import { expect, type Page, test } from "@playwright/test";

const TITLE = "Offline Test Book";

interface OutboxOp {
  method: string;
  path: string;
  body: Record<string, unknown> | null;
  dead: boolean;
}

async function waitForServiceWorker(page: Page) {
  await page.evaluate(async () => {
    await navigator.serviceWorker.ready;
  });
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
}

async function waitForQueryCache(page: Page) {
  await page.waitForFunction(
    async () => {
      const db = await new Promise<IDBDatabase>((resolve) => {
        const request = indexedDB.open("libris");
        request.onsuccess = () => resolve(request.result);
      });
      if (!db.objectStoreNames.contains("kv")) {
        return false;
      }
      return new Promise<boolean>((resolve) => {
        const request = db.transaction("kv").objectStore("kv").get("query-cache");
        request.onsuccess = () => resolve(Boolean(request.result));
      });
    },
    undefined,
    { timeout: 15_000 },
  );
}

async function readOutbox(page: Page): Promise<OutboxOp[]> {
  return page.evaluate(async () => {
    const db = await new Promise<IDBDatabase>((resolve) => {
      const request = indexedDB.open("libris");
      request.onsuccess = () => resolve(request.result);
    });
    if (!db.objectStoreNames.contains("outbox")) {
      return [];
    }
    return new Promise<OutboxOp[]>((resolve) => {
      const request = db.transaction("outbox").objectStore("outbox").getAll();
      request.onsuccess = () => resolve(request.result as OutboxOp[]);
    });
  });
}

async function cacheEntries(page: Page): Promise<Record<string, string[]>> {
  return page.evaluate(async () => {
    const result: Record<string, string[]> = {};
    for (const name of await caches.keys()) {
      if (name.startsWith("workbox")) {
        continue;
      }
      const cache = await caches.open(name);
      result[name] = (await cache.keys()).map((request) => new URL(request.url).pathname);
    }
    return result;
  });
}

async function revealReaderChrome(page: Page) {
  await page.mouse.move(400, 80);
  await page.waitForTimeout(150);
}

async function bookId(page: Page): Promise<string> {
  const response = await page.request.get("/api/books");
  const body = (await response.json()) as { books: { id: string; title: string }[] };
  const book = body.books.find((entry) => entry.title === TITLE);
  if (!book) {
    throw new Error("sample book is missing");
  }
  return book.id;
}

async function openBookFromLibrary(page: Page) {
  await page.getByRole("link", { name: new RegExp(`Open ${TITLE}`) }).click();
  await page.getByRole("link", { name: /^(Read|Continue Reading)$/ }).click();
  await page.waitForSelector("foliate-view");
  await page.waitForTimeout(1500);
}

async function setStatus(page: Page, status: string) {
  await page.getByRole("button", { name: new RegExp(`Manage ${TITLE}`) }).click();
  await page.getByRole("menuitemradio", { name: status, exact: true }).click();
}

test("reads and writes offline, then syncs with the server", async ({ page, context }) => {
  const id = await bookId(page);
  await page.goto("/library");
  await waitForServiceWorker(page);
  await openBookFromLibrary(page);

  await page.waitForFunction(async () => {
    const cache = await caches.open("libris-media");
    const keys = await cache.keys();
    return keys.some((request) => request.url.endsWith("/file"));
  });
  await waitForQueryCache(page);

  await context.setOffline(true);
  await expect(page.locator(".sidebar__status")).toHaveCount(0);
  await page.reload();
  await page.waitForSelector("foliate-view");
  await expect(page.locator(".reader__bottom-book")).toContainText(TITLE);

  await revealReaderChrome(page);
  await page.getByRole("button", { name: "Reader menu" }).click();
  await page.getByRole("menuitemcheckbox", { name: "Add bookmark" }).click();
  await expect
    .poll(async () => (await readOutbox(page)).some((op) => op.path.startsWith("/api/annotations/")))
    .toBe(true);

  await page.getByRole("link", { name: "Back to book" }).click({ force: true });
  await expect(page.locator(".sidebar__status")).toContainText(/Offline · \d+ to sync/);

  await setStatus(page, "Finished");
  await expect
    .poll(async () =>
      (await readOutbox(page)).some((op) => op.method === "PATCH" && op.path === `/api/books/${id}`),
    )
    .toBe(true);

  await page.getByRole("link", { name: "Reading Now" }).click();
  await page.getByRole("button", { name: "Edit" }).click();
  await page.getByRole("button", { name: "45", exact: true }).click();
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.locator(".goal__summary")).toContainText("45 minutes");

  await context.setOffline(false);
  await expect(page.locator(".sidebar__status")).toContainText("Online", { timeout: 30_000 });
  await expect.poll(async () => (await readOutbox(page)).length, { timeout: 15_000 }).toBe(0);

  const book = await (await page.request.get(`/api/books/${id}`)).json();
  expect(book.status).toBe("finished");
  const annotations = await (await page.request.get(`/api/books/${id}/annotations`)).json();
  expect(annotations.annotations).toHaveLength(1);
  expect(annotations.annotations[0].kind).toBe("bookmark");
  const settings = await (await page.request.get("/api/settings")).json();
  expect(settings.daily_goal_minutes).toBe(45);

  await page.goto(`/books/${id}/read`);
  await page.waitForSelector("foliate-view");
  await revealReaderChrome(page);
  await page.getByRole("button", { name: "Reader menu" }).click();
  await expect(page.getByRole("menuitemcheckbox", { name: "Remove bookmark" })).toBeVisible();
});

test("pinned books stay readable after clearing the automatic cache", async ({ page, context }) => {
  const id = await bookId(page);
  await page.goto("/library");
  await waitForServiceWorker(page);
  // Opening the book fills the automatic cache, as on a normal first read.
  await openBookFromLibrary(page);
  await page.waitForFunction(async () => {
    const cache = await caches.open("libris-media");
    const keys = await cache.keys();
    return keys.some((request) => request.url.endsWith("/file"));
  });
  await page.getByRole("link", { name: "Back to book" }).click({ force: true });
  await expect(page.getByRole("button", { name: "Pin for Offline", exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Pin for Offline", exact: true }).click();
  await expect(page.locator(".pin-toggle")).toContainText("Pinned Offline");
  expect((await cacheEntries(page))["libris-pinned"]).toContain(`/api/books/${id}/file`);

  await page.getByRole("link", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Clear Automatic Cache" }).click();
  await expect.poll(async () => (await cacheEntries(page))["libris-media"] ?? []).toHaveLength(0);

  await context.setOffline(true);
  await page.goto("/library");
  await page.waitForTimeout(500);
  await page.getByRole("link", { name: new RegExp(`Open ${TITLE}`) }).click();
  await page.getByRole("link", { name: /^(Read|Continue Reading)$/ }).click();
  await page.waitForSelector("foliate-view");
  await expect(page.locator(".reader__bottom-book")).toContainText(TITLE);

  await page.getByRole("link", { name: "Back to book" }).click({ force: true });
  await expect(page.getByRole("link", { name: /^(Read|Continue Reading)$/ })).toBeVisible();
  await page.getByRole("button", { name: "Pinned Offline", exact: true }).click();
  await expect(page.getByRole("button", { name: "Pin for Offline", exact: true })).toBeVisible();
  expect((await cacheEntries(page))["libris-pinned"] ?? []).not.toContain(`/api/books/${id}/file`);
});

test("a conflicting offline edit adopts the newer server record", async ({ page, context }) => {
  const id = await bookId(page);
  await page.goto("/library");
  await waitForServiceWorker(page);
  await page.getByRole("link", { name: new RegExp(`Open ${TITLE}`) }).click();
  await waitForQueryCache(page);

  await setStatus(page, "Want to Read");
  await expect
    .poll(async () => (await (await page.request.get(`/api/books/${id}`)).json()).status)
    .toBe("want");

  await context.setOffline(true);
  await page.waitForTimeout(300);
  await setStatus(page, "Finished");
  await expect
    .poll(async () =>
      (await readOutbox(page)).some((op) => op.method === "PATCH" && op.path === `/api/books/${id}`),
    )
    .toBe(true);

  const newer = await page.request.patch(`/api/books/${id}`, {
    headers: { "X-Libris-Request": "1" },
    data: { status: "reading", updated_at: Date.now() + 5_000 },
  });
  expect(newer.ok()).toBe(true);

  await context.setOffline(false);
  await expect(page.locator(".toast")).toContainText("another device");
  await expect.poll(async () => (await readOutbox(page)).length, { timeout: 15_000 }).toBe(0);

  await page.getByRole("button", { name: new RegExp(`Manage ${TITLE}`) }).click();
  await expect(page.getByRole("menuitemradio", { name: "Reading", exact: true })).toHaveAttribute(
    "data-state",
    "checked",
  );
});
