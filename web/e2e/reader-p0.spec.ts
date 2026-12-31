import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { expect, type APIRequestContext, type Page, test } from "@playwright/test";

const TITLE = "P0 Reader Regression";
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
  return body.books.find((book) => book.title === TITLE);
}

async function seedReader(request: APIRequestContext): Promise<Book> {
  let book = await bookByTitle(request);
  if (!book) {
    const fixture = await readFile(fileURLToPath(new URL("./fixtures/reader-p0.epub", import.meta.url)));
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

async function openReader(page: Page, id: string) {
  await page.goto(`/books/${id}/read`);
  await page.waitForSelector("foliate-view");
  await page.waitForTimeout(1500);
}

async function idleRelocates(page: Page, ms: number): Promise<number> {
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

async function location(page: Page) {
  return page.evaluate(() => {
    const view = document.querySelector("foliate-view");
    return {
      fraction: view?.lastLocation?.fraction ?? null,
      cfi: view?.lastLocation?.cfi ?? null,
    };
  });
}

async function selectVisibleText(page: Page, frame: ReturnType<Page["frames"]>[number]) {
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

test("reader settles when reader settings exist, keeps selection, saves progress and leaves", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/library");
  const book = await seedReader(page.request);
  await openReader(page, book.id);

  const initial = await location(page);
  expect(initial.cfi).not.toBeNull();

  // The old implementation emitted thousands of relocations while idle.
  expect(await idleRelocates(page, 1500)).toBeLessThan(5);

  // A selection must survive long enough to create a highlight.
  const frame = page.frames().find((candidate) => candidate !== page.mainFrame());
  expect(frame).toBeDefined();
  if (!frame) {
    return;
  }
  await selectVisibleText(page, frame);
  await expect(page.locator(".selection")).toBeVisible();
  await page.waitForTimeout(1200);
  await expect(page.locator(".selection")).toBeVisible();
  expect(await idleRelocates(page, 800)).toBeLessThan(5);

  await page.locator(".selection__dot").first().click();
  await page.waitForTimeout(600);
  expect(await frame.evaluate(() => document.getSelection()?.toString())).toBe("");
  const annotations = await (await page.request.get(`/api/books/${book.id}/annotations`)).json();
  expect(annotations.annotations.some((annotation: { kind: string }) => annotation.kind === "highlight")).toBe(true);

  // Turning a page must persist the new position promptly.
  await page.mouse.click(700, 700);
  await page.waitForTimeout(200);
  const before = await location(page);
  await page.keyboard.press("ArrowRight");
  await page.waitForTimeout(1500);
  const after = await location(page);
  expect(after.cfi).not.toBe(before.cfi);
  const progress = await (await page.request.get(`/api/books/${book.id}/progress`)).json();
  expect(progress.cfi).toBe(after.cfi);

  // Back must unmount the reader and render the detail page.
  await page.mouse.move(400, 20);
  await page.waitForTimeout(250);
  await page.locator(".reader__back").click({ force: true });
  await expect(page.locator(".reader")).toHaveCount(0);
  await expect(page.locator(".page--detail")).toBeVisible();

  // Reopening resumes the saved position instead of restarting the book.
  await page.getByRole("link", { name: /^(Read|Continue Reading)$/ }).click();
  await page.waitForSelector("foliate-view");
  await page.waitForTimeout(1500);
  const resumed = await location(page);
  expect(Math.abs((resumed.fraction ?? 0) - (progress.fraction ?? 0))).toBeLessThan(0.05);
  expect(await idleRelocates(page, 1000)).toBeLessThan(5);

  // The original regression surfaced after a settings write followed by a
  // reload. This path must stay settled and must not throw during teardown.
  await page.mouse.move(400, 20);
  await page.waitForTimeout(200);
  await page.getByRole("button", { name: "Appearance" }).click();
  await page.getByRole("button", { name: "Increase text size" }).click();
  await page.waitForTimeout(600);
  expect(await idleRelocates(page, 1000)).toBeLessThan(5);

  await page.reload();
  await page.waitForSelector("foliate-view");
  await page.waitForTimeout(1500);
  expect(await idleRelocates(page, 1500)).toBeLessThan(5);
  expect(pageErrors).toEqual([]);
});
