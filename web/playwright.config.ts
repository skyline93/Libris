import { defineConfig } from "@playwright/test";

const port = process.env.LIBRIS_E2E_PORT ?? "8091";
const external = process.env.LIBRIS_E2E_URL;
const baseURL = external ?? `http://127.0.0.1:${port}`;

export default defineConfig({
  testDir: "./e2e",
  timeout: 90_000,
  expect: { timeout: 10_000 },
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  projects: [
    { name: "setup", testMatch: /auth\.setup\.ts/ },
    {
      name: "chromium",
      dependencies: ["setup"],
      testIgnore: /auth\.setup\.ts/,
      use: { storageState: "e2e/.auth/state.json" },
    },
  ],
  use: {
    baseURL,
    locale: "en-US",
    headless: true,
    serviceWorkers: "allow",
    // CI installs Playwright's Chromium; locally the installed Chrome is used.
    channel: process.env.CI ? undefined : "chrome",
  },
  webServer: external
    ? undefined
    : {
        command: "node e2e/server.mjs",
        url: `${baseURL}/api/health`,
        reuseExistingServer: false,
        timeout: 60_000,
      },
});
