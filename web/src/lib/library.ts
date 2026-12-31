import type { BookSort, ReadingStatus } from "../api/client";

export const SORT_OPTIONS: { value: BookSort; labelKey: string }[] = [
  { value: "recent", labelKey: "sort.recent" },
  { value: "title", labelKey: "sort.title" },
  { value: "author", labelKey: "sort.author" },
  { value: "added", labelKey: "sort.added" },
];

export const STATUS_OPTIONS: { value: ReadingStatus; labelKey: string }[] = [
  { value: "none", labelKey: "status.none" },
  { value: "want", labelKey: "status.want" },
  { value: "reading", labelKey: "status.reading" },
  { value: "finished", labelKey: "status.finished" },
];

export function parseSort(value: string | null): BookSort {
  return SORT_OPTIONS.some((option) => option.value === value) ? (value as BookSort) : "recent";
}

export function parseStatus(value: string | null): ReadingStatus | undefined {
  switch (value) {
    case "none":
    case "want":
    case "reading":
    case "finished":
      return value;
    default:
      return undefined;
  }
}

/** Build a library URL, changing only the given query keys. */
export function libraryHref(
  current: URLSearchParams,
  patch: Record<string, string | null>,
): string {
  const next = new URLSearchParams(current);
  for (const [key, value] of Object.entries(patch)) {
    if (value === null) {
      next.delete(key);
    } else {
      next.set(key, value);
    }
  }
  const query = next.toString();
  return query ? `/library?${query}` : "/library";
}
