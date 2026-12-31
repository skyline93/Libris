import { expect, test } from "@playwright/test";
import {
  idleRelocates,
  openReader,
  readerLocation,
  seedReader,
  selectVisibleText,
} from "./reader-fixture";

test.use({ viewport: { width: 1440, height: 900 } });

test("reader settles when reader settings exist, keeps selection, saves progress and leaves", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/library");
  const book = await seedReader(page.request);
  await openReader(page, book.id);

  const initial = await readerLocation(page);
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
  expect(
    annotations.annotations.some((annotation: { kind: string }) => annotation.kind === "highlight"),
  ).toBe(true);

  // Turning a page must persist the new position promptly.
  await page.mouse.click(700, 400);
  await page.waitForTimeout(200);
  const before = await readerLocation(page);
  await page.keyboard.press("ArrowRight");
  await page.waitForTimeout(1500);
  const after = await readerLocation(page);
  expect(after.cfi).not.toBe(before.cfi);
  const progress = await (await page.request.get(`/api/books/${book.id}/progress`)).json();
  expect(progress.cfi).toBe(after.cfi);

  // Back must unmount the reader and render the detail page.
  await page.mouse.move(400, 20);
  await page.waitForTimeout(250);
  await page.locator(".reader__float-back").click({ force: true });
  await expect(page.locator(".reader")).toHaveCount(0);
  await expect(page.locator(".page--detail")).toBeVisible();

  // Reopening resumes the saved position instead of restarting the book.
  await page.getByRole("link", { name: /^(Read|Continue Reading)$/ }).click();
  await page.waitForSelector("foliate-view");
  await page.waitForTimeout(1500);
  const resumed = await readerLocation(page);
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
