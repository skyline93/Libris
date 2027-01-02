/**
 * Signs in once and stores the session for every other spec.
 *
 * The server password is the one `server.mjs` starts with; an external server
 * (`LIBRIS_E2E_URL`) must be configured with `LIBRIS_E2E_PASSWORD` to match.
 */

import { mkdir } from "node:fs/promises";
import path from "node:path";
import { expect, test as setup } from "@playwright/test";

const SECRET = process.env.LIBRIS_E2E_PASSWORD ?? "e2e-test-secret";
const STATE = path.join("e2e", ".auth", "state.json");

setup("sign in", async ({ page }) => {
  await page.goto("/login");
  await page.locator('input[type="password"]').fill(SECRET);
  await page.getByRole("button", { name: /sign in/i }).click();
  await page.waitForURL(/\/library$/);
  await expect(page.locator(".window")).toBeVisible();

  await mkdir(path.dirname(STATE), { recursive: true });
  await page.context().storageState({ path: STATE });
});
