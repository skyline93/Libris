import type { Annotation, HighlightColor } from "../api/client";

/** Highlight colours offered in the selection popover. */
export const HIGHLIGHT_COLORS: { name: HighlightColor; label: string; css: string }[] = [
  { name: "yellow", label: "Yellow", css: "#ffd60a" },
  { name: "green", label: "Green", css: "#30d158" },
  { name: "blue", label: "Blue", css: "#64d2ff" },
  { name: "pink", label: "Pink", css: "#ff6482" },
  { name: "purple", label: "Purple", css: "#bf5af2" },
  { name: "underline", label: "Underline", css: "#ff9f0a" },
];

export function colorCss(color: HighlightColor | null): string {
  return HIGHLIGHT_COLORS.find((entry) => entry.name === color)?.css ?? "#ffd60a";
}

/** The text a client needs when creating an annotation. */
export interface NewAnnotation {
  cfi: string;
  text: string;
  prefix: string | null;
  suffix: string | null;
  sectionHref: string | null;
  fraction: number;
}

/** A selection plus the viewport point where its popover should appear. */
export interface SelectionPoint extends NewAnnotation {
  x: number;
  y: number;
}

export function buildAnnotation(
  bookId: string,
  color: HighlightColor,
  selection: NewAnnotation,
  note: string | null,
  now: number,
): Annotation {
  return {
    id: crypto.randomUUID(),
    book_id: bookId,
    kind: "highlight",
    color,
    cfi: selection.cfi,
    section_href: selection.sectionHref,
    fraction: selection.fraction,
    text: selection.text,
    prefix: selection.prefix,
    suffix: selection.suffix,
    note,
    created_at: now,
    updated_at: now,
    deleted_at: null,
  };
}

export function buildBookmark(
  bookId: string,
  cfi: string,
  text: string,
  sectionHref: string | null,
  fraction: number,
  now: number,
): Annotation {
  return {
    id: crypto.randomUUID(),
    book_id: bookId,
    kind: "bookmark",
    color: null,
    cfi,
    section_href: sectionHref,
    fraction,
    text,
    prefix: null,
    suffix: null,
    note: null,
    created_at: now,
    updated_at: now,
    deleted_at: null,
  };
}
