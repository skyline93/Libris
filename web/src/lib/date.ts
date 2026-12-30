/** Local calendar helpers for reading statistics. */

/** A local date as `YYYY-MM-DD`, which is what the stats API stores. */
export function localDay(date: Date = new Date()): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/** The last `count` local days, oldest first, ending today. */
export function recentDays(count: number): string[] {
  const days: string[] = [];
  const today = new Date();
  for (let offset = count - 1; offset >= 0; offset -= 1) {
    const date = new Date(today);
    date.setDate(today.getDate() - offset);
    days.push(localDay(date));
  }
  return days;
}
