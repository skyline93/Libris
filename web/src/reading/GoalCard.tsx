import * as Tooltip from "@radix-ui/react-tooltip";
import { useTranslation } from "react-i18next";
import { useReadingStats, useSettings } from "../api/queries";
import { localDay, recentDays } from "../lib/date";
import { dayLong, weekdayNarrow } from "../lib/format";
import { GoalEditor } from "./GoalEditor";

const WEEK_DAYS = 7;

/** Today's reading against the daily goal, with a compact week strip. */
export function GoalCard() {
  const { t } = useTranslation();
  const settings = useSettings();
  const days = recentDays(WEEK_DAYS);
  const from = days[0] ?? localDay();
  const to = days[days.length - 1] ?? localDay();
  const stats = useReadingStats(from, to);
  const goal = settings.data?.daily_goal_minutes ?? 30;

  const secondsByDay = new Map((stats.data?.days ?? []).map((day) => [day.day, day.seconds]));
  const minutes = days.map((day) => Math.round((secondsByDay.get(day) ?? 0) / 60));
  const todayMinutes = minutes[minutes.length - 1] ?? 0;
  const weekMinutes = Math.round((stats.data?.total_seconds ?? 0) / 60);
  const hasReading = (stats.data?.total_seconds ?? 0) > 0;
  const peak = Math.max(goal, ...minutes, 1);
  const today = days[days.length - 1] ?? localDay();

  return (
    <section className="goal" aria-labelledby="goal-title">
      <div className="goal__header">
        <h2 id="goal-title" className="section-title">
          {t("goal.title")}
        </h2>
        <GoalEditor
          value={goal}
          trigger={
            <button type="button" className="button--plain">
              {t("goal.edit")}
            </button>
          }
        />
      </div>

      <p className="goal__summary">{t("goal.today", { minutes: todayMinutes, goal })}</p>
      <p className="goal__week">{t("goal.week", { minutes: weekMinutes })}</p>

      {stats.isPending && <p className="goal__empty">{t("goal.loading")}</p>}
      {stats.isError && !stats.data && <p className="goal__empty">{t("goal.error")}</p>}

      {stats.data && !hasReading && <p className="goal__empty">{t("goal.none")}</p>}

      {stats.data && hasReading && (
        <div className="goal__chart">
          <Tooltip.Provider delayDuration={220}>
            <div
              className="goal__plot"
              role="img"
              aria-label={t("goal.aria", { today: todayMinutes, goal })}
            >
              <span
                className="goal__rule"
                style={{ bottom: `${(goal / peak) * 100}%` }}
                aria-hidden="true"
              />
              {days.map((day, index) => {
                const value = minutes[index] ?? 0;
                const height = (value / peak) * 100;
                const isToday = day === today;
                return (
                  <Tooltip.Root key={day}>
                    <Tooltip.Trigger asChild>
                      <span className="goal__col" aria-hidden="true">
                        {isToday && (
                          <span
                            className="goal__value"
                            style={{ bottom: `calc(${height}% + 4px)` }}
                          >
                            {t("goal.valueShort", { value })}
                          </span>
                        )}
                        <span
                          className={isToday ? "goal__bar goal__bar--today" : "goal__bar"}
                          style={{ height: `${height}%` }}
                        />
                      </span>
                    </Tooltip.Trigger>
                    <Tooltip.Portal>
                      <Tooltip.Content className="ui-tooltip" sideOffset={6}>
                        {t("goal.tooltip", { day: dayLong(day), count: value })}
                      </Tooltip.Content>
                    </Tooltip.Portal>
                  </Tooltip.Root>
                );
              })}
            </div>
          </Tooltip.Provider>

          <div className="goal__days" aria-hidden="true">
            {days.map((day) => (
              <span
                key={day}
                className={
                  day === today ? "goal__day-label goal__day-label--today" : "goal__day-label"
                }
              >
                {weekdayNarrow(day)}
              </span>
            ))}
          </div>

          <table className="visually-hidden">
            <caption>{t("goal.tableCaption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("goal.day")}</th>
                <th scope="col">{t("goal.minutes")}</th>
              </tr>
            </thead>
            <tbody>
              {days.map((day, index) => (
                <tr key={day}>
                  <th scope="row">{dayLong(day)}</th>
                  <td>{minutes[index] ?? 0}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
