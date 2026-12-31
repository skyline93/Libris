import { useClientConfig, useSettings } from "../api/queries";
import { GoalEditor } from "../reading/GoalEditor";
import { OfflineStorage } from "./OfflineStorage";

export function SettingsPage() {
  const config = useClientConfig();
  const settings = useSettings();
  const goal = settings.data?.daily_goal_minutes ?? 30;

  return (
    <section className="page page--settings">
      <div className="list">
        <section className="list__group">
          <h2 className="list__heading">Reading</h2>
          <div className="list__box">
            <div className="list__row">
              <span className="list__label">Daily goal</span>
              <span className="list__value">
                {goal} minutes{" "}
                <GoalEditor
                  value={goal}
                  trigger={
                    <button type="button" className="button--plain">
                      Change…
                    </button>
                  }
                />
              </span>
            </div>
          </div>
        </section>

        <OfflineStorage />

        <section className="list__group">
          <h2 className="list__heading">About</h2>
          <div className="list__box">
            <div className="list__row">
              <span className="list__label">Server</span>
              <span className="list__value">
                {config.isPending && "Checking…"}
                {config.isError && "Unreachable"}
                {config.data && `Libris ${config.data.version}`}
              </span>
            </div>
            <div className="list__row">
              <span className="list__label">License</span>
              <span className="list__value">MIT</span>
            </div>
          </div>
        </section>
      </div>
    </section>
  );
}
