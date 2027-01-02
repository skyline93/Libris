import { useTranslation } from "react-i18next";
import { useClientConfig, useSettings } from "../api/queries";
import { AccountSection } from "../auth/AccountSection";
import { setLocale } from "../i18n";
import { GoalEditor } from "../reading/GoalEditor";
import { OfflineStorage } from "./OfflineStorage";

export function SettingsPage() {
  const { t, i18n } = useTranslation();
  const config = useClientConfig();
  const settings = useSettings();
  const goal = settings.data?.daily_goal_minutes ?? 30;

  return (
    <section className="page page--settings">
      <div className="list">
        <section className="list__group">
          <h2 className="list__heading">{t("settings.reading")}</h2>
          <div className="list__box">
            <div className="list__row">
              <span className="list__label">{t("settings.dailyGoal")}</span>
              <span className="list__value">
                {t("settings.minutes", { count: goal })}{" "}
                <GoalEditor
                  value={goal}
                  trigger={
                    <button type="button" className="button--plain">
                      {t("common.change")}
                    </button>
                  }
                />
              </span>
            </div>
          </div>
        </section>

        <section className="list__group">
          <h2 className="list__heading">{t("settings.language")}</h2>
          <div className="list__box">
            <div className="list__row">
              <span className="list__label">{t("settings.language")}</span>
              <span className="list__value">
                <select
                  className="language-select"
                  aria-label={t("settings.language")}
                  value={i18n.language}
                  onChange={(event) => void setLocale(event.target.value)}
                >
                  <option value="en">{t("settings.languageEnglish")}</option>
                  <option value="zh-CN">{t("settings.languageChinese")}</option>
                </select>
              </span>
            </div>
          </div>
        </section>

        <AccountSection />

        <OfflineStorage />

        <section className="list__group">
          <h2 className="list__heading">{t("settings.about")}</h2>
          <div className="list__box">
            <div className="list__row">
              <span className="list__label">{t("settings.server")}</span>
              <span className="list__value">
                {config.isPending && t("settings.checking")}
                {config.isError && t("settings.unreachable")}
                {config.data && `Libris ${config.data.version}`}
              </span>
            </div>
            <div className="list__row">
              <span className="list__label">{t("settings.license")}</span>
              <span className="list__value">MIT</span>
            </div>
          </div>
        </section>
      </div>
    </section>
  );
}
