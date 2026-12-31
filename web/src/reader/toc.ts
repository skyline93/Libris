import i18n from "../i18n";
import type { FoliateTocItem } from "./foliate-types";

/** Resolve a foliate label, which is either a string or a language map. */
export function labelOf(label: FoliateTocItem["label"] | undefined, fallback = ""): string {
  if (!label) {
    return fallback;
  }
  if (typeof label === "string") {
    return label;
  }
  const language = i18n.language;
  const short = language.split("-")[0] ?? language;
  return label[language] ?? label[short] ?? label.en ?? Object.values(label)[0] ?? fallback;
}

export interface FlatTocItem {
  label: string;
  href: string;
  depth: number;
}

/** Flatten the book's nested table of contents. */
export function flattenToc(items: FoliateTocItem[] | undefined, depth = 0): FlatTocItem[] {
  if (!items) {
    return [];
  }
  return items.flatMap((item) => [
    { label: labelOf(item.label), href: item.href, depth },
    ...flattenToc(item.subitems, depth + 1),
  ]);
}
