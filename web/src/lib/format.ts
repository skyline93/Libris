/** Small formatters shared by the library, detail and goal views. */

export function formatDate(ms: number): string {
  return new Date(ms).toLocaleDateString("en-US", {
    year: "numeric",
    month: "long",
    day: "numeric",
  });
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/** An ISO date from EPUB metadata, or the raw value when it cannot be parsed. */
export function formatPublished(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : formatDate(date.getTime());
}

/** A human language name for an EPUB language tag. */
export function languageName(code: string): string {
  try {
    return new Intl.DisplayNames(["en"], { type: "language" }).of(code) ?? code;
  } catch {
    return code;
  }
}

/** A quiet phrase for the book's last open time. */
export function openedLabel(ms: number | null): string {
  if (!ms) {
    return "Not opened yet";
  }
  const days = Math.floor((Date.now() - ms) / 86_400_000);
  if (days <= 0) {
    return "Opened today";
  }
  if (days === 1) {
    return "Opened yesterday";
  }
  if (days < 7) {
    return `Opened ${days} days ago`;
  }
  return `Opened ${formatDate(ms)}`;
}

/** Parsing at noon keeps the calendar day stable across time zones. */
function localNoon(day: string): Date {
  return new Date(`${day}T12:00:00`);
}

export function weekdayNarrow(day: string): string {
  return localNoon(day).toLocaleDateString("en-US", { weekday: "narrow" });
}

export function dayLong(day: string): string {
  return localNoon(day).toLocaleDateString("en-US", {
    weekday: "long",
    month: "short",
    day: "numeric",
  });
}

export function minutesLabel(seconds: number): string {
  return `${Math.round(seconds / 60)} min`;
}
