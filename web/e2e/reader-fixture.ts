import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { expect, type APIRequestContext, type Frame, type Page } from "@playwright/test";

export const READER_TITLE = "P0 Reader Regression";
const READER_SETTINGS = {
  fontSize: 18,
  lineHeight: 1.6,
  theme: "paper",
  margins: "medium",
  fontFamily: "publisher",
  columns: 2,
};
const WRITE_HEADERS = { "X-Libris-Request": "1" };

interface Book {
  id: string;
  title: string;
}

async function bookByTitle(request: APIRequestContext): Promise<Book | undefined> {
  const response = await request.get("/api/books");
  const body = (await response.json()) as { books: Book[] };
  return body.books.find((book) => book.title === READER_TITLE);
}

/** Upload the long reader fixture and turn on server reader settings. */
export async function seedReader(request: APIRequestContext): Promise<Book> {
  let book = await bookByTitle(request);
  if (!book) {
    const fixture = await readFile(
      fileURLToPath(new URL("./fixtures/reader-p0.epub", import.meta.url)),
    );
    const imported = await request.post("/api/books?filename=reader-p0.epub", {
      headers: { ...WRITE_HEADERS, "Content-Type": "application/epub+zip" },
      data: fixture,
    });
    expect(imported.ok()).toBeTruthy();
    book = await bookByTitle(request);
  }
  if (!book) {
    throw new Error("reader fixture was not imported");
  }
  const settings = await request.put("/api/settings", {
    headers: { ...WRITE_HEADERS, "Content-Type": "application/json" },
    data: { daily_goal_minutes: 30, reader: READER_SETTINGS },
  });
  expect(settings.ok()).toBeTruthy();
  return book;
}

export async function openReader(page: Page, id: string) {
  await page.goto(`/books/${id}/read`);
  await page.waitForSelector("foliate-view");
  // The controller only reports ready after the opening navigation and layout
  // are applied; a fixed delay races that on a slow runner.
  await page.waitForFunction(() => !document.querySelector(".reader__loading"));
  await page.waitForTimeout(300);
}

/**
 * Wait until the chapter iframe stops moving. Opening a book lays out once with
 * the default styles and again once settings and fonts settle; a selection made
 * between the two passes can end up on a different page than the highlight it
 * turns into.
 */
export async function settleReaderLayout(page: Page) {
  const stable = await page.evaluate(async () => {
    const view = document.querySelector("foliate-view");
    const frame = view?.renderer?.getContents?.()[0]?.doc?.defaultView?.frameElement;
    if (!frame) {
      return false;
    }
    let previous = "";
    let quiet = 0;
    for (let attempt = 0; attempt < 100; attempt += 1) {
      const rect = frame.getBoundingClientRect();
      const current = `${rect.left}:${rect.top}:${rect.width}`;
      quiet = current === previous ? quiet + 1 : 0;
      previous = current;
      if (quiet >= 3) {
        return true;
      }
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    return false;
  });
  expect(stable).toBe(true);
}

export async function idleRelocates(page: Page, ms: number): Promise<number> {
  return page.evaluate(
    (duration) =>
      new Promise<number>((resolve) => {
        const view = document.querySelector("foliate-view");
        if (!view) {
          resolve(-1);
          return;
        }
        let count = 0;
        const listener = () => {
          count += 1;
        };
        view.addEventListener("relocate", listener);
        setTimeout(() => {
          view.removeEventListener("relocate", listener);
          resolve(count);
        }, duration);
      }),
    ms,
  );
}

export async function readerLocation(page: Page) {
  return page.evaluate(() => {
    const view = document.querySelector("foliate-view");
    return {
      fraction: view?.lastLocation?.fraction ?? null,
      cfi: view?.lastLocation?.cfi ?? null,
    };
  });
}

export async function selectVisibleText(page: Page, frame: Frame) {
  const target = await page.evaluate(() => {
    const view = document.querySelector("foliate-view");
    const content = view?.renderer?.getContents?.()[0];
    const doc = content?.doc;
    if (!doc) {
      return null;
    }
    const frame = doc.defaultView?.frameElement?.getBoundingClientRect();
    const paragraph = [...doc.querySelectorAll("p")].find((element) => {
      const rect = element.getBoundingClientRect();
      const x = (frame?.left ?? 0) + rect.left;
      const y = (frame?.top ?? 0) + rect.top;
      return x > 0 && x < 700 && y > 120 && y < 700;
    });
    if (!paragraph) {
      return null;
    }
    const rect = paragraph.getBoundingClientRect();
    return { x: (frame?.left ?? 0) + rect.left + 4, y: (frame?.top ?? 0) + rect.top + 10 };
  });
  expect(target).not.toBeNull();
  if (!target) {
    return;
  }
  await page.mouse.move(target.x, target.y);
  await page.mouse.down();
  await page.mouse.move(target.x + 220, target.y, { steps: 12 });
  await page.mouse.up();
  await page.waitForTimeout(400);
  expect(await frame.evaluate(() => document.getSelection()?.toString())).not.toBe("");
}

export async function chromeState(page: Page) {
  return page.locator(".reader-chrome").evaluate((element) => ({
    hidden: element.classList.contains("reader-chrome--hidden"),
    inert: element.inert,
  }));
}
