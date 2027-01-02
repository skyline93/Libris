import { expect, test } from "@playwright/test";
import { chromeState, openReader, readerLocation, seedReader } from "./reader-fixture";

async function swipe(
  page: import("@playwright/test").Page,
  from: { x: number; y: number },
  to: { x: number; y: number },
) {
  const session = await page.context().newCDPSession(page);
  await session.send("Input.dispatchTouchEvent", {
    type: "touchStart",
    touchPoints: [{ x: from.x, y: from.y, id: 1 }],
  });
  for (let step = 1; step <= 10; step += 1) {
    await session.send("Input.dispatchTouchEvent", {
      type: "touchMove",
      touchPoints: [
        {
          x: from.x + ((to.x - from.x) * step) / 10,
          y: from.y + ((to.y - from.y) * step) / 10,
          id: 1,
        },
      ],
    });
    await page.waitForTimeout(16);
  }
  await session.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await page.waitForTimeout(900);
}

test.describe("desktop reader chrome", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("floating chrome, page buttons, swipes and keyboard", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));

    await page.goto("/library");
    const book = await seedReader(page.request);
    await openReader(page, book.id);

    await expect(page.locator(".reader__bar")).toHaveCount(0);
    const boxes = await page.evaluate(() => {
      const box = (selector: string) => {
        const element = document.querySelector(selector);
        if (!element) {
          return null;
        }
        const rect = element.getBoundingClientRect();
        return { left: rect.left, right: rect.right, width: rect.width, height: rect.height };
      };
      return {
        back: box(".reader__float-back"),
        actions: box(".reader__float-actions"),
        bottom: box(".reader__float-bottom"),
        overflow: document.documentElement.scrollWidth,
      };
    });
    expect(boxes.back?.width).toBeGreaterThanOrEqual(44);
    expect(boxes.back?.height).toBeGreaterThanOrEqual(44);
    expect(boxes.actions?.right).toBeLessThanOrEqual(1440);
    expect(boxes.overflow).toBe(1440);
    const actionSizes = await page
      .locator(".reader__float-actions button")
      .evaluateAll((buttons) =>
        buttons.map((button) => {
          const rect = button.getBoundingClientRect();
          return { width: rect.width, height: rect.height };
        }),
      );
    for (const size of actionSizes) {
      expect(size.width).toBeGreaterThanOrEqual(44);
      expect(size.height).toBeGreaterThanOrEqual(44);
    }

    await page.waitForTimeout(3000);
    expect(await chromeState(page)).toEqual({ hidden: true, inert: true });

    // A mouse move wakes the chrome.
    await page.mouse.move(700, 700);
    await page.waitForTimeout(250);
    expect(await chromeState(page)).toEqual({ hidden: false, inert: false });
    await expect(page.locator(".reader__slider")).toBeVisible();

    // Taps on the page edges toggle the chrome instead of turning the page.
    const beforeTaps = await readerLocation(page);
    await page.mouse.click(1300, 450);
    await page.waitForTimeout(300);
    expect(await chromeState(page)).toEqual({ hidden: true, inert: true });
    expect((await readerLocation(page)).fraction).toBe(beforeTaps.fraction);

    // The pager buttons in the margins do turn pages.
    await page.mouse.move(700, 700);
    await page.waitForTimeout(250);
    const beforeNext = await readerLocation(page);
    await page.locator(".reader__page-turn--next").click();
    await expect
      .poll(async () => (await readerLocation(page)).fraction)
      .not.toBe(beforeNext.fraction);
    expect((await chromeState(page)).hidden).toBe(true);

    await page.mouse.move(700, 700);
    await page.waitForTimeout(250);
    const beforePrev = await readerLocation(page);
    await page.locator(".reader__page-turn--prev").click();
    await expect
      .poll(async () => (await readerLocation(page)).fraction)
      .not.toBe(beforePrev.fraction);

    // Keyboard page turns never reveal the buttons.
    expect((await chromeState(page)).hidden).toBe(true);
    const beforeQuietKey = await readerLocation(page);
    const shownByKey = await page.evaluate(async () => {
      const chrome = document.querySelector(".reader-chrome");
      if (!chrome) {
        return true;
      }
      let shown = false;
      const observer = new MutationObserver(() => {
        if (!chrome.classList.contains("reader-chrome--hidden")) {
          shown = true;
        }
      });
      observer.observe(chrome, { attributes: true, attributeFilter: ["class"] });
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 600));
      observer.disconnect();
      return shown;
    });
    expect(shownByKey).toBe(false);
    await expect
      .poll(async () => (await readerLocation(page)).fraction)
      .not.toBe(beforeQuietKey.fraction);

    // Trackpad horizontal swipe.
    const beforeWheel = await readerLocation(page);
    await page.mouse.move(700, 450);
    await page.mouse.wheel(500, 0);
    await expect
      .poll(async () => (await readerLocation(page)).fraction)
      .not.toBe(beforeWheel.fraction);

    // Mouse drag from the page margin is a swipe, not a text selection.
    const beforeDrag = await readerLocation(page);
    await page.mouse.move(85, 450);
    await page.mouse.down();
    await page.mouse.move(120, 450, { steps: 8 });
    await page.mouse.up();
    await expect
      .poll(async () => (await readerLocation(page)).fraction)
      .not.toBe(beforeDrag.fraction);

    // Contents opens from the floating menu and Escape closes it.
    await page.mouse.move(700, 20);
    await page.waitForTimeout(200);
    await page.getByRole("button", { name: "Reader menu" }).click();
    await page.getByRole("menuitem", { name: "Contents" }).click();
    await expect(page.locator(".reader__panel")).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(page.locator(".reader__panel")).toHaveCount(0);

    // Arrow keys still turn pages after the menu trigger had focus.
    await page.getByRole("button", { name: "Reader menu" }).click();
    await page.keyboard.press("Escape");
    const beforeKey = await readerLocation(page);
    await page.keyboard.press("ArrowRight");
    await expect
      .poll(async () => (await readerLocation(page)).fraction)
      .not.toBe(beforeKey.fraction);

    // The appearance popover returns focus to its trigger; arrows still work.
    await page.mouse.move(700, 20);
    await page.waitForTimeout(250);
    await page.getByRole("button", { name: "Appearance" }).click();
    await page.keyboard.press("Escape");
    const beforeAppearanceKey = await readerLocation(page);
    await page.keyboard.press("ArrowRight");
    await expect
      .poll(async () => (await readerLocation(page)).fraction)
      .not.toBe(beforeAppearanceKey.fraction);

    await page.mouse.move(700, 20);
    await page.waitForTimeout(200);
    await page.locator(".reader__float-back").click({ force: true });
    await expect(page.locator(".reader")).toHaveCount(0);
    await expect(page.locator(".page--detail")).toBeVisible();
    expect(errors).toEqual([]);
  });
});

test.describe("touch reader chrome", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test("tap reveals chrome, edge taps keep the page, swipe turns it, Back works", async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));

    await page.goto("/library");
    const book = await seedReader(page.request);
    await openReader(page, book.id);

    await page.waitForTimeout(3000);
    expect(await chromeState(page)).toEqual({ hidden: true, inert: true });

    await page.touchscreen.tap(195, 400);
    await page.waitForTimeout(300);
    expect(await chromeState(page)).toEqual({ hidden: false, inert: false });

    await page.waitForTimeout(3000);
    expect((await chromeState(page)).hidden).toBe(true);

    // Edge taps reveal the chrome; they do not turn the page.
    const beforeEdgeTap = await readerLocation(page);
    await page.touchscreen.tap(340, 400);
    await page.waitForTimeout(300);
    expect(await chromeState(page)).toEqual({ hidden: false, inert: false });
    expect((await readerLocation(page)).fraction).toBe(beforeEdgeTap.fraction);

    // Touch layouts page by swipe; the margin buttons would sit on the text.
    await expect(page.locator(".reader__page-turn--next")).toBeHidden();

    const beforeSwipe = await readerLocation(page);
    await swipe(page, { x: 330, y: 420 }, { x: 60, y: 420 });
    await expect
      .poll(async () => (await readerLocation(page)).fraction)
      .not.toBe(beforeSwipe.fraction);
    expect((await chromeState(page)).hidden).toBe(true);

    // Narrow layout must not overlap the floating controls or overflow.
    await page.setViewportSize({ width: 320, height: 568 });
    await page.waitForTimeout(400);
    const narrow = await page.evaluate(() => {
      const box = (selector: string) => {
        const element = document.querySelector(selector);
        if (!element) {
          return null;
        }
        const rect = element.getBoundingClientRect();
        return { left: rect.left, right: rect.right };
      };
      return {
        back: box(".reader__float-back"),
        actions: box(".reader__float-actions"),
        overflow: document.documentElement.scrollWidth,
      };
    });
    expect(narrow.overflow).toBe(320);
    expect(narrow.actions?.left ?? 0).toBeGreaterThan(narrow.back?.right ?? 0);

    // Back is reachable after waking the chrome with a center tap.
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForTimeout(400);
    await page.touchscreen.tap(195, 400);
    await page.waitForTimeout(300);
    expect((await chromeState(page)).hidden).toBe(false);
    await page.touchscreen.tap(32, 32);
    await page.waitForTimeout(800);
    await expect(page.locator(".reader")).toHaveCount(0);
    await expect(page.locator(".page--detail")).toBeVisible();
    expect(errors).toEqual([]);
  });
});
