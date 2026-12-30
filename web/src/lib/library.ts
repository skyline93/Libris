import type { BookSort, ReadingStatus } from "../api/client";

export const SORT_OPTIONS: { value: BookSort; label: string }[] = [
  { value: "recent", label: "Recently Read" },
  { value: "title", label: "Title" },
  { value: "author", label: "Author" },
  { value: "added", label: "Date Added" },
];

export const STATUS_OPTIONS: { value: ReadingStatus; label: string }[] = [
  { value: "none", label: "Not Started" },
  { value: "want", label: "Want to Read" },
  { value: "reading", label: "Reading" },
  { value: "finished", label: "Finished" },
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
