import { useEffect, useState } from "react";
import { useClientConfig, useReadingStats, useSaveSettings, useSettings } from "../api/queries";
import { localDay, recentDays } from "../lib/date";

const WEEK_DAYS = 7;
const DEFAULT_GOAL = 30;
const MAX_GOAL = 1440;

export function SettingsPage() {
  const config = useClientConfig();
  const settings = useSettings();
  const saveSettings = useSaveSettings();
  const days = recentDays(WEEK_DAYS);
  const firstDay = days[0] ?? localDay();
  const lastDay = days[days.length - 1] ?? localDay();
  const stats = useReadingStats(firstDay, lastDay);
  const goal = settings.data?.daily_goal_minutes ?? DEFAULT_GOAL;
  const [draft, setDraft] = useState(String(goal));

  useEffect(() => {
    setDraft(String(goal));
  }, [goal]);

  const commitGoal = () => {
    const minutes = Number.parseInt(draft, 10);
    if (!Number.isFinite(minutes) || minutes < 1 || minutes > MAX_GOAL) {
      setDraft(String(goal));
      return;
    }
    if (minutes !== goal) {
      saveSettings.mutate(minutes);
    }
  };

  const secondsByDay = new Map((stats.data?.days ?? []).map((day) => [day.day, day.seconds]));
  const todayMinutes = Math.round((secondsByDay.get(localDay()) ?? 0) / 60);
  const weekMinutes = Math.round((stats.data?.total_seconds ?? 0) / 60);
  const peak = Math.max(goal * 60, ...days.map((day) => secondsByDay.get(day) ?? 0));

  return (
    <section className="page">
      <header className="page__header">
        <h1 className="page__title">Settings</h1>
      </header>

      <div className="cards">
        <section className="card">
          <h2 className="card__title">Daily goal</h2>
          <label className="card__field">
            <span>Minutes per day</span>
            <input
              type="number"
              min={1}
              max={MAX_GOAL}
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              onBlur={commitGoal}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.currentTarget.blur();
                }
              }}
            />
          </label>
          <p className="card__hint">
            {saveSettings.isPending
              ? "Saving…"
              : saveSettings.isError
                ? "Could not save the goal."
                : `Today: ${todayMinutes} of ${goal} minutes.`}
          </p>
        </section>

        <section className="card">
          <h2 className="card__title">Reading this week</h2>
          <ol className="week">
            {days.map((day) => {
              const seconds = secondsByDay.get(day) ?? 0;
              const percent = peak > 0 ? Math.round((seconds / peak) * 100) : 0;
              return (
                <li key={day} className="week__row">
                  <span className="week__label">{day.slice(5)}</span>
                  <span className="week__bar">
                    <span className="week__fill" style={{ width: `${percent}%` }} />
                  </span>
                  <span className="week__value">{Math.round(seconds / 60)} min</span>
                </li>
              );
            })}
          </ol>
          <p className="card__hint">
            {stats.isPending
              ? "Loading…"
              : stats.isError
                ? "Could not load reading time."
                : `${weekMinutes} minutes in the last ${WEEK_DAYS} days.`}
          </p>
        </section>
      </div>

      <dl className="settings">
        <dt>Server</dt>
        <dd>
          {config.isPending && "Checking…"}
          {config.isError && "Unreachable"}
          {config.data && `Libris ${config.data.version}`}
        </dd>
      </dl>
    </section>
  );
}
