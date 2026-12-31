import { afterAll, describe, expect, it } from "vitest";
import { formatDate } from "../lib/format";
import { labelOf } from "../reader/toc";
import i18n from "./index";

describe("localization", () => {
  afterAll(async () => {
    await i18n.changeLanguage("en");
  });

  it("selects TOC labels for the active language", async () => {
    await i18n.changeLanguage("zh-CN");
    expect(labelOf({ en: "Chapter", "zh-CN": "章", href: "ch1.xhtml" })).toBe("章");
    await i18n.changeLanguage("en");
    expect(labelOf({ en: "Chapter", "zh-CN": "章", href: "ch1.xhtml" })).toBe("Chapter");
  });

  it("formats dates with the active locale", async () => {
    await i18n.changeLanguage("zh-CN");
    expect(formatDate(Date.UTC(2026, 0, 15))).toContain("2026");
    expect(formatDate(Date.UTC(2026, 0, 15))).toContain("年");
    await i18n.changeLanguage("en");
    expect(formatDate(Date.UTC(2026, 0, 15))).toContain("January");
  });
});
