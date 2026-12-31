/** Small formatters shared by the library, detail and goal views. */

import i18n, { currentLocale } from "../i18n";

export function formatDate(ms: number, locale = currentLocale()): string {
  return new Date(ms).toLocaleDateString(locale, {
    year: "numeric",
    month: "long",
    day: "numeric",
  });
}

export function formatBytes(bytes: number): string {
  const number = new Intl.NumberFormat(currentLocale());
  if (bytes >= 1024 * 1024) {
    return `${number.format(Number((bytes / (1024 * 1024)).toFixed(1)))} MB`;
  }
  return `${number.format(Math.max(1, Math.round(bytes / 1024)))} KB`;
}

/** An ISO date from EPUB metadata, or the raw value when it cannot be parsed. */
export function formatPublished(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : formatDate(date.getTime());
}

/** A human language name for an EPUB language tag. */
export function languageName(code: string): string {
  try {
    return new Intl.DisplayNames([currentLocale()], { type: "language" }).of(code) ?? code;
  } catch {
    return code;
  }
}

/** A quiet phrase for the book's last open time. */
export function openedLabel(ms: number | null): string {
  if (!ms) {
    return i18n.t("reading.openedNotYet");
  }
  const days = Math.floor((Date.now() - ms) / 86_400_000);
  if (days <= 0) {
    return i18n.t("reading.openedToday");
  }
  if (days === 1) {
    return i18n.t("reading.openedYesterday");
  }
  if (days < 7) {
    return i18n.t("reading.openedDaysAgo", { count: days });
  }
  return i18n.t("reading.openedOn", { date: formatDate(ms) });
}

/** Parsing at noon keeps the calendar day stable across time zones. */
function localNoon(day: string): Date {
  return new Date(`${day}T12:00:00`);
}

export function weekdayNarrow(day: string): string {
  return localNoon(day).toLocaleDateString(currentLocale(), { weekday: "narrow" });
}

export function dayLong(day: string): string {
  return localNoon(day).toLocaleDateString(currentLocale(), {
    weekday: "long",
    month: "short",
    day: "numeric",
  });
}
