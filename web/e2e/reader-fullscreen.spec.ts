import { expect, test } from "@playwright/test";
import { openReader, seedReader } from "./reader-fixture";

test.describe("reader fullscreen", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("toggles browser fullscreen and exits when leaving the reader", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));

    await page.goto("/library");
    const book = await seedReader(page.request);
    await openReader(page, book.id);

    const actions = page.locator(".reader__float-actions button");
    const fullscreen = actions.nth(0);
    await expect(actions.nth(0)).toHaveAttribute("aria-label", "Fullscreen");
    await expect(actions.nth(1)).toHaveAttribute("aria-label", "Reader menu");
    await expect(actions.nth(2)).toHaveAttribute("aria-label", "Appearance");
    await expect(fullscreen).toHaveAttribute("aria-pressed", "false");

    await fullscreen.click();
    await expect.poll(() => page.evaluate(() => document.fullscreenElement !== null)).toBe(true);
    await expect(fullscreen).toHaveAttribute("aria-label", "Exit fullscreen");
    await expect(fullscreen).toHaveAttribute("aria-pressed", "true");

    // The browser's own exit path keeps the button in sync.
    await page.evaluate(() => document.exitFullscreen());
    await expect(fullscreen).toHaveAttribute("aria-label", "Fullscreen");
    await expect(fullscreen).toHaveAttribute("aria-pressed", "false");

    // Leaving the reader must not leave the rest of the app fullscreen.
    await fullscreen.click();
    await expect.poll(() => page.evaluate(() => document.fullscreenElement !== null)).toBe(true);
    await page.locator(".reader__float-back").click();
    await expect(page).toHaveURL(/\/books\//);
    await expect
      .poll(() => page.evaluate(() => document.fullscreenElement === null))
      .toBe(true);

    expect(errors).toEqual([]);
  });
});
