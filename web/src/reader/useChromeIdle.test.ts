import { describe, expect, it } from "vitest";
import { isPageTurnKey } from "./useChromeIdle";

describe("reader chrome idle", () => {
  it("keeps the controls hidden while the keyboard turns pages", () => {
    for (const key of ["ArrowLeft", "ArrowRight", "PageUp", "PageDown", " ", "Home", "End"]) {
      expect(isPageTurnKey(key)).toBe(true);
    }
  });

  it("lets other keyboard input wake the controls", () => {
    for (const key of ["Escape", "a", "Shift", "Tab"]) {
      expect(isPageTurnKey(key)).toBe(false);
    }
  });
});
