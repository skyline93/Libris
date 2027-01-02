/**
 * The reader-side assistant: an answer with citations, and a refusal when the
 * book has no evidence. The endpoint is the scripted mock in `mock-llm.mjs`.
 */

import { expect, test } from "@playwright/test";
import { openReader, seedReader, selectVisibleText, settleReaderLayout } from "./reader-fixture";

async function openAssistant(page: import("@playwright/test").Page) {
  await page.getByRole("button", { name: "Reader menu" }).click();
  await page.getByRole("menuitem", { name: "Assistant" }).click();
  const drawer = page.getByRole("dialog", { name: "Assistant" });
  await expect(drawer).toBeVisible();
  return drawer;
}

async function ask(drawer: import("@playwright/test").Locator, question: string) {
  await drawer.getByRole("textbox", { name: "Ask about this book…" }).fill(question);
  await drawer.getByRole("button", { name: "Ask", exact: true }).click();
}

test("answers with a cited claim and jumps to its section", async ({ page }) => {
  const book = await seedReader(page.request);
  await openReader(page, book.id);
  const drawer = await openAssistant(page);

  await ask(drawer, "What does the Regression chapter say?");
  await expect(drawer.locator(".assistant__claim-text")).toContainText("The passage opens with");
  const quote = await drawer.locator(".assistant__quote").innerText();
  expect(quote.length).toBeGreaterThan(0);

  // The citation opens the chapter the claim came from and closes the drawer.
  await drawer.getByRole("button", { name: "Section 1" }).click();
  await expect(drawer).toBeHidden();
});

test("refuses when the book has no evidence", async ({ page }) => {
  const book = await seedReader(page.request);
  await openReader(page, book.id);
  const drawer = await openAssistant(page);

  await ask(drawer, "Who is the unicorn?");
  await expect(drawer.locator(".assistant__refusal")).toContainText(
    "does not contain evidence",
  );
  await expect(drawer.locator(".assistant__claim-text")).toHaveCount(0);
});

test("asks about a selection and cites the passage it came from", async ({ page }) => {
  const book = await seedReader(page.request);
  await openReader(page, book.id);
  await settleReaderLayout(page);
  const frame = page.frames().find((candidate) => candidate !== page.mainFrame());
  expect(frame).toBeDefined();
  if (!frame) {
    return;
  }
  await selectVisibleText(page, frame);
  await page.locator(".selection").getByRole("button", { name: "Ask" }).click();

  const drawer = page.getByRole("dialog", { name: "Assistant" });
  await expect(drawer).toBeVisible();
  const selected = await drawer.locator(".assistant__selection-text").innerText();
  expect(selected.length).toBeGreaterThan(0);

  await drawer.getByRole("textbox", { name: "Ask about this book…" }).fill("What does this say?");
  await drawer.getByRole("button", { name: "Ask", exact: true }).click();
  await expect(drawer.locator(".assistant__claim-text")).toBeVisible();

  // The citation points at the passage that contains both the selection and the quote.
  const label = await drawer.getByRole("button", { name: /^Section / }).innerText();
  const section = Number(label.replace(/\D+/g, "")) - 1;
  const passages = (await (await page.request.get(`/api/books/${book.id}/passages?section=${section}`)).json())
    .passages as { text: string }[];
  const quote = await drawer.locator(".assistant__quote").innerText();
  expect(passages.some((passage) => passage.text.includes(quote) && passage.text.includes(selected))).toBe(true);
});
