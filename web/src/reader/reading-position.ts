/** Converts the engine's page-end fraction into the position at the page start. */

import type { FoliateView, RelocateDetail } from "./foliate-types";

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

/**
 * foliate's SectionProgress reports the end of the visible page. The reader
 * displays and persists the start of that page instead: opening a chapter
 * should read 0%, and the slider should not be half a page ahead.
 */
export function visiblePositionFraction(view: FoliateView, detail: RelocateDetail): number {
  const end = detail.fraction;
  if (end === null || !Number.isFinite(end)) {
    return 0;
  }
  if (end >= 1 - 1e-6) {
    return 1;
  }
  const index = detail.section?.current;
  const renderer = view.renderer;
  const pages = renderer?.pages;
  const page = renderer?.page;
  const fractions = view.getSectionFractions?.();
  if (index === undefined || !fractions || !pages || pages <= 2 || page === undefined) {
    return clamp(end, 0, 1);
  }
  const sectionStart = fractions[index];
  const sectionEnd = fractions[index + 1];
  if (sectionStart === undefined || sectionEnd === undefined) {
    return clamp(end, 0, 1);
  }
  const pageStart = clamp((page - 1) / (pages - 2), 0, 1);
  return clamp(sectionStart + pageStart * (sectionEnd - sectionStart), 0, 1);
}
