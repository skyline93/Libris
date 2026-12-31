import { expect, test } from "@playwright/test";
import { openReader, readerLocation, seedReader } from "./reader-fixture";

async function showChrome(page: import("@playwright/test").Page) {
  await page.mouse.move(500, 100);
  await page.waitForTimeout(200);
}

async function openToc(page: import("@playwright/test").Page) {
  await showChrome(page);
  await page.getByRole("button", { name: "Reader menu" }).click();
  await page.getByRole("menuitem", { name: "Contents" }).click();
}

async function openAppearance(page: import("@playwright/test").Page) {
  await showChrome(page);
  await page.getByRole("button", { name: "Appearance" }).click();
}

async function computedFontSize(page: import("@playwright/test").Page) {
  return page.evaluate(() => {
    const view = document.querySelector("foliate-view");
    const content = view?.renderer?.getContents?.()[0];
    return content ? getComputedStyle(content.doc.body).fontSize : null;
  });
}

async function visibleText(page: import("@playwright/test").Page) {
  return page.evaluate(() => {
    const view = document.querySelector("foliate-view");
    return view?.lastLocation?.range?.toString() ?? "";
  });
}

async function percent(page: import("@playwright/test").Page) {
  return (await page.locator(".reader__percent").textContent()) ?? "";
}

test.describe("settings and progress", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("chapter starts, slider, anchor, theme, per-book scope and reset", async ({ page }) => {
    await page.goto("/library");
    const book = await seedReader(page.request);
    await openReader(page, book.id);

    // Chapter starts report the start of the chapter, not the end of its first page.
    await openToc(page);
    await page.locator(".toc__item").first().click();
    await page.waitForTimeout(700);
    expect(await percent(page)).toBe("0%");

    await openToc(page);
    await page.locator(".toc__item").nth(1).click();
    await page.waitForTimeout(700);
    expect(await percent(page)).toBe("13%");

    // The slider follows the displayed page-start position.
    await page.evaluate(() => {
      const slider = document.querySelector(".reader__slider");
      if (!slider) {
        return;
      }
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
      setter?.call(slider, "0.3");
      slider.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await page.waitForTimeout(800);
    const sliderPercent = Number.parseInt(await percent(page), 10);
    expect(sliderPercent).toBeGreaterThanOrEqual(25);
    expect(sliderPercent).toBeLessThanOrEqual(35);
    const sliderValue = await page.locator(".reader__slider").inputValue();
    expect(Math.abs(Number(sliderValue) - sliderPercent / 100)).toBeLessThan(0.03);

    // A font change keeps the reading anchor visible.
    const marker = (await visibleText(page)).trim().slice(0, 30);
    expect(marker.length).toBeGreaterThan(10);
    const beforeFont = Number.parseInt(await percent(page), 10);
    await openAppearance(page);
    await page.getByRole("button", { name: "Increase text size" }).click();
    await page.waitForTimeout(700);
    await page.keyboard.press("Escape");
    expect(await visibleText(page)).toContain(marker);
    expect(Math.abs(Number.parseInt(await percent(page), 10) - beforeFont)).toBeLessThanOrEqual(5);

    // Repeated changes must not accumulate a backwards drift.
    await openAppearance(page);
    for (let step = 0; step < 4; step += 1) {
      await page.getByRole("button", { name: "Increase text size" }).click();
      await page.waitForTimeout(200);
    }
    await page.waitForTimeout(500);
    await page.keyboard.press("Escape");
    expect(await visibleText(page)).toContain(marker);
    expect(Math.abs(Number.parseInt(await percent(page), 10) - beforeFont)).toBeLessThanOrEqual(5);

    // theme-color follows the reader theme.
    await openAppearance(page);
    await page.getByRole("button", { name: "Night" }).click();
    await page.waitForTimeout(300);
    await expect(page.locator('meta[name="theme-color"]')).toHaveAttribute("content", "#000000");
    await page.getByRole("button", { name: "Paper" }).click();
    await page.waitForTimeout(300);
    await expect(page.locator('meta[name="theme-color"]')).toHaveAttribute("content", "#ffffff");
    await page.keyboard.press("Escape");

    // Per-book settings are written to the book, not the global defaults.
    const globalBefore = await (await page.request.get("/api/settings")).json();
    await openAppearance(page);
    await page.getByRole("button", { name: "This book" }).click();
    await page.waitForTimeout(150);
    const fontBefore = Number(await page.locator(".reader-stepper__value").first().textContent());
    await page.getByRole("button", { name: "Increase text size" }).click();
    await page.waitForTimeout(700);
    await page.keyboard.press("Escape");
    const bookAfter = await (await page.request.get(`/api/books/${book.id}`)).json();
    expect(bookAfter.reader_overrides?.fontSize).toBe(fontBefore + 1);
    const globalAfter = await (await page.request.get("/api/settings")).json();
    expect(globalAfter.reader?.fontSize).toBe(globalBefore.reader?.fontSize);

    await page.reload();
    await page.waitForSelector("foliate-view");
    await page.waitForTimeout(1500);
    expect(await computedFontSize(page)).toBe(`${fontBefore + 1}px`);

    // Another book keeps the global font size.
    const books = await (await page.request.get("/api/books")).json();
    const sample = books.books.find(
      (entry: { title: string }) => entry.title === "Offline Test Book",
    );
    if (!sample) {
      throw new Error("sample book is missing");
    }
    await openReader(page, sample.id);
    expect(await computedFontSize(page)).toBe(`${globalBefore.reader?.fontSize}px`);

    // Below the two-column threshold the UI reports the effective layout.
    await page.setViewportSize({ width: 900, height: 800 });
    await openAppearance(page);
    await expect(page.getByRole("button", { name: "Single" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    await expect(page.getByRole("button", { name: "Double" })).toBeDisabled();
    await page.keyboard.press("Escape");

    await page.setViewportSize({ width: 1440, height: 900 });
    await openAppearance(page);
    await expect(page.getByRole("button", { name: "Double" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    await page.keyboard.press("Escape");

    // Reset returns this book to the defaults.
    await page.goto(`/books/${book.id}/read`);
    await page.waitForSelector("foliate-view");
    await page.waitForTimeout(1500);
    await openAppearance(page);
    await page.getByRole("button", { name: "Reset to defaults" }).click();
    await page.waitForTimeout(700);
    await page.keyboard.press("Escape");
    expect(await computedFontSize(page)).toBe("18px");
    await expect
      .poll(
        async () =>
          (await (await page.request.get(`/api/books/${book.id}`)).json()).reader_overrides,
        { timeout: 5000 },
      )
      .toBeNull();
    expect(await readerLocation(page)).not.toBeNull();
  });
});

test.describe("mobile margins", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test("narrow and wide margins change the reading width", async ({ page }) => {
    await page.goto("/library");
    const book = await seedReader(page.request);
    await openReader(page, book.id);

    await page.waitForTimeout(2600);
    await page.touchscreen.tap(195, 400);
    await page.waitForTimeout(300);
    await page.getByRole("button", { name: "Appearance" }).click();
    await page.getByRole("button", { name: "Narrow" }).click();
    await page.waitForTimeout(600);
    const narrow = await page
      .locator("foliate-view")
      .evaluate((element) => element.getBoundingClientRect().width);

    await page.getByRole("button", { name: "Wide" }).click();
    await page.waitForTimeout(600);
    const wide = await page
      .locator("foliate-view")
      .evaluate((element) => element.getBoundingClientRect().width);

    expect(narrow).toBeGreaterThan(wide + 30);
    await page.keyboard.press("Escape");
  });
});
