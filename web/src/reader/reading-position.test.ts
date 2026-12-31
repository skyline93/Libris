import { describe, expect, it } from "vitest";
import type { FoliateView, RelocateDetail } from "./foliate-types";
import { visiblePositionFraction } from "./reading-position";

function viewWith(page: number, pages: number): FoliateView {
  return {
    renderer: { page, pages },
    getSectionFractions: () => [0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1],
  } as unknown as FoliateView;
}

function detail(fraction: number): RelocateDetail {
  return { cfi: "epubcfi(/6/2!/4)", fraction, section: { current: 0, total: 8 } };
}

describe("visiblePositionFraction", () => {
  it("reports the start of a chapter, not the end of its first page", () => {
    expect(visiblePositionFraction(viewWith(1, 4), detail(0.0625))).toBe(0);
  });

  it("reports the start of the second page", () => {
    expect(visiblePositionFraction(viewWith(2, 4), detail(0.125))).toBeCloseTo(0.0625);
  });

  it("reports 100% only on the final page of the book", () => {
    expect(visiblePositionFraction(viewWith(2, 4), detail(1))).toBe(1);
  });

  it("falls back to the engine fraction without paginator metrics", () => {
    const view = { renderer: {} } as unknown as FoliateView;
    expect(visiblePositionFraction(view, detail(0.42))).toBe(0.42);
  });
});
