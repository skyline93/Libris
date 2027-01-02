import { expect, test } from "@playwright/test";
import {
  openReader,
  readerLocation,
  seedReader,
  selectVisibleText,
  settleReaderLayout,
} from "./reader-fixture";

test("language switch translates the app and persists", async ({ page }) => {
  await page.goto("/settings");
  await expect(page.locator("body")).toContainText("Settings");
  await page.locator(".language-select").selectOption("zh-CN");
  await expect(page.locator("html")).toHaveAttribute("lang", "zh-CN");
  await expect(page.locator("body")).toContainText("设置");
  await expect(page.locator("body")).toContainText("书库");

  await page.reload();
  await expect(page.locator(".language-select")).toHaveValue("zh-CN");
  await expect(page.locator("body")).toContainText("设置");

  const book = await seedReader(page.request);
  await openReader(page, book.id);
  await expect(page.locator(".reader__float-back")).toHaveAttribute("aria-label", "返回图书");
  await expect(page.getByRole("button", { name: "全屏" })).toBeVisible();
  await expect(page.getByRole("button", { name: "阅读器菜单" })).toBeVisible();
  await page.getByRole("button", { name: "外观" }).click();
  await expect(page.locator(".reader-popover")).toContainText("字号");
  await page.keyboard.press("Escape");
});

test("highlight editor edits a note and deletes the highlight", async ({ page }) => {
  await page.goto("/library");
  const book = await seedReader(page.request);
  await openReader(page, book.id);
  await settleReaderLayout(page);

  interface StoredAnnotation {
    id: string;
    kind: string;
    cfi: string;
    note: string | null;
    deleted_at: number | null;
  }
  const annotations = async (): Promise<StoredAnnotation[]> =>
    (await (await page.request.get(`/api/books/${book.id}/annotations`)).json()).annotations;
  // Earlier specs share the book, so only the highlight this test creates counts.
  const before = new Set((await annotations()).map((annotation) => annotation.id));

  // selectionchange alone (touch handles / keyboard selection) must open the popover.
  const picked = await page.evaluate(() => {
    const view = document.querySelector("foliate-view");
    const content = view?.renderer?.getContents?.()[0];
    const doc = content?.doc;
    if (!doc) {
      return "no-chapter";
    }
    const frame = doc.defaultView?.frameElement?.getBoundingClientRect();
    const offsetLeft = frame?.left ?? 0;
    const paragraph = [...doc.querySelectorAll("p")].find((element) => {
      const rect = element.getBoundingClientRect();
      // The paginator lays every page of the chapter side by side, so only a
      // paragraph inside the visible column can host an on-screen selection.
      return (
        rect.top > 100 &&
        rect.top < 700 &&
        offsetLeft + rect.left >= 0 &&
        offsetLeft + rect.right <= window.innerWidth
      );
    });
    if (!paragraph?.firstChild) {
      return "no-visible-paragraph";
    }
    const range = doc.createRange();
    range.setStart(paragraph.firstChild, 0);
    range.setEnd(paragraph.firstChild, Math.min(30, paragraph.firstChild.textContent?.length ?? 0));
    const selection = doc.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);
    return "selected";
  });
  expect(picked).toBe("selected");
  await expect(page.locator(".selection")).toBeVisible();
  // The popover sits above the text and its arrow points at the selection.
  const placement = await page.evaluate(() => {
    const view = document.querySelector("foliate-view");
    const doc = view?.renderer?.getContents?.()[0]?.doc;
    const selection = doc?.getSelection();
    const popover = document.querySelector<HTMLElement>(".selection");
    if (!doc || !selection?.rangeCount || !popover) {
      return null;
    }
    const range = selection.getRangeAt(0).getBoundingClientRect();
    const frame = doc.defaultView?.frameElement?.getBoundingClientRect();
    const box = popover.getBoundingClientRect();
    const arrowX = Number.parseFloat(
      getComputedStyle(popover).getPropertyValue("--arrow-x"),
    );
    const left = (frame?.left ?? 0) + range.left;
    const right = (frame?.left ?? 0) + range.right;
    const top = (frame?.top ?? 0) + range.top;
    return {
      side: popover.dataset.placement,
      gap: top - box.bottom,
      arrowDelta: Math.abs(box.left + arrowX - (left + right) / 2),
    };
  });
  expect(placement?.side).toBe("above");
  expect(placement?.gap).toBeGreaterThanOrEqual(0);
  expect(placement?.gap).toBeLessThan(20);
  expect(placement?.arrowDelta).toBeLessThan(2);
  expect(
    await page.evaluate(() => Boolean(document.activeElement?.closest(".selection"))),
  ).toBe(true);
  await page.locator(".selection__dot").first().click();
  await expect
    .poll(async () =>
      (await annotations()).some(
        (annotation) => annotation.kind === "highlight" && !before.has(annotation.id),
      ),
    )
    .toBe(true);
  const highlight = (await annotations()).find(
    (annotation) => annotation.kind === "highlight" && !before.has(annotation.id),
  );
  expect(highlight).toBeDefined();
  if (!highlight) {
    return;
  }

  // Click the highlighted text itself. The overlayer can hold highlights from
  // other specs, so resolve this annotation's own CFI instead of taking the
  // first painted rect.
  const pointFor = async (cfi: string) =>
    page.evaluate(async (value) => {
      const view = document.querySelector("foliate-view");
      const resolved = await view.resolveNavigation(value);
      const content = view.renderer.getContents().find((entry) => entry.index === resolved.index);
      const range = resolved.anchor(content.doc);
      const rect = range.getClientRects()[0] ?? range.getBoundingClientRect();
      const frame = content.doc.defaultView.frameElement.getBoundingClientRect();
      return {
        x: frame.left + rect.left + rect.width / 2,
        y: frame.top + rect.top + rect.height / 2,
      };
    }, cfi);

  await settleReaderLayout(page);
  const point = await pointFor(highlight.cfi);
  await page.mouse.click(point.x, point.y);
  await expect(page.locator(".annotation")).toBeVisible();
  expect(
    await page.evaluate(() => Boolean(document.activeElement?.closest(".annotation"))),
  ).toBe(true);
  await page.locator(".annotation textarea").fill("Updated note");
  await page.locator(".annotation .selection__button--primary").click();
  await expect
    .poll(async () => (await annotations()).find((item) => item.id === highlight.id)?.note)
    .toBe("Updated note");

  const reopen = await pointFor(highlight.cfi);
  await page.mouse.click(reopen.x, reopen.y);
  await expect(page.locator(".annotation")).toBeVisible();
  await page.locator(".annotation .selection__button").first().click();
  await expect
    .poll(async () => (await annotations()).find((item) => item.id === highlight.id)?.deleted_at)
    .not.toBeNull();
});

test("search opens the exact match and Back keeps the query", async ({ page }) => {
  await page.goto("/library");
  await seedReader(page.request);
  await page.locator(".search__input").fill("paragraph 1");
  await expect(page.locator(".search-results__summary")).toContainText("paragraph 1");
  await expect(page.locator(".search-group__count")).toContainText("chapters with matches");
  const hit = page.locator(".search-hit").first();
  await expect(hit).toHaveAttribute("href", /match=paragraph/);
  await hit.click();
  await page.waitForSelector("foliate-view");
  await page.waitForTimeout(1200);

  const found = await page.evaluate(() => {
    const view = document.querySelector("foliate-view");
    const content = view?.renderer?.getContents?.()[0];
    return {
      text: view?.lastLocation?.range?.toString() ?? "",
      flash:
        content?.overlayer?.element?.querySelectorAll("rect").length ?? 0,
    };
  });
  expect(found.text.toLowerCase()).toContain("paragraph 1");
  expect(found.flash).toBeGreaterThan(0);

  await page.mouse.move(300, 20);
  await page.waitForTimeout(200);
  await page.locator(".reader__float-back").click({ force: true });
  await expect(page).toHaveURL(/\/library\?/);
  expect(new URL(page.url()).searchParams.get("q")).toBe("paragraph 1");
});

test("stored RTL locale keeps the shell inside the viewport", async ({ page }) => {
  await page.goto("/settings");
  await page.evaluate(() => localStorage.setItem("libris.locale", "ar"));
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
  const width = await page.evaluate(() => ({
    viewport: window.innerWidth,
    page: document.documentElement.scrollWidth,
  }));
  expect(width.page).toBeLessThanOrEqual(width.viewport);
});

test("reader panels trap focus and shortcuts reach the ends", async ({ page }) => {
  await page.goto("/library");
  const book = await seedReader(page.request);
  await openReader(page, book.id);

  await page.mouse.move(400, 20);
  await page.waitForTimeout(200);
  await page.getByRole("button", { name: "Reader menu" }).click();
  await page.getByRole("menuitem", { name: "Contents" }).click();
  await expect(page.locator(".reader__panel")).toHaveAttribute("aria-modal", "true");
  await page.waitForTimeout(300);
  expect(
    await page.evaluate(() =>
      Boolean(document.activeElement?.closest(".reader__panel")),
    ),
  ).toBe(true);
  await page.keyboard.press("Escape");
  await expect(page.locator(".reader__panel")).toHaveCount(0);

  await page.keyboard.press("Home");
  await expect(page.locator(".reader__percent")).toHaveText("0%");
  await page.keyboard.press("End");
  await expect(page.locator(".reader__percent")).toHaveText("100%");
  await expect.poll(async () => (await readerLocation(page)).cfi).not.toBeNull();
});
