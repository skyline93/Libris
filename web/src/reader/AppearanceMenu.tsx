import { useTranslation } from "react-i18next";
import type { ColumnCount, FontFamily, MarginSize, ReaderSettings, ThemeName } from "./settings";
import { themeOptions } from "./settings";
import type { SettingsScope } from "./useReaderSettings";

interface AppearanceMenuProps {
  settings: ReaderSettings;
  effectiveColumns: 1 | 2;
  canDouble: boolean;
  onChange: (patch: Partial<ReaderSettings>) => void;
  onReset: () => void;
  scope: SettingsScope;
  onScopeChange: (scope: SettingsScope) => void;
}

const MARGINS: { value: MarginSize; labelKey: string }[] = [
  { value: "narrow", labelKey: "appearance.narrow" },
  { value: "medium", labelKey: "appearance.medium" },
  { value: "wide", labelKey: "appearance.wide" },
];

const FONTS: { value: FontFamily; labelKey: string }[] = [
  { value: "publisher", labelKey: "appearance.publisher" },
  { value: "serif", labelKey: "appearance.serif" },
];

const COLUMNS: { value: ColumnCount; labelKey: string }[] = [
  { value: 1, labelKey: "appearance.single" },
  { value: 2, labelKey: "appearance.double" },
];

export function AppearanceMenu({
  settings,
  effectiveColumns,
  canDouble,
  onChange,
  onReset,
  scope,
  onScopeChange,
}: AppearanceMenuProps) {
  const { t } = useTranslation();
  return (
    <div>
      <section>
        <h3 className="appearance__label">{t("appearance.applyTo")}</h3>
        <div className="segmented segmented--fill">
          <button
            type="button"
            className={
              scope === "global" ? "segmented__item segmented__item--active" : "segmented__item"
            }
            aria-pressed={scope === "global"}
            onClick={() => onScopeChange("global")}
          >
            {t("appearance.allBooks")}
          </button>
          <button
            type="button"
            className={
              scope === "book" ? "segmented__item segmented__item--active" : "segmented__item"
            }
            aria-pressed={scope === "book"}
            onClick={() => onScopeChange("book")}
          >
            {t("appearance.thisBook")}
          </button>
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">{t("appearance.theme")}</h3>
        <div className="swatches">
          {themeOptions().map((theme) => (
            <button
              key={theme.name}
              type="button"
              className={settings.theme === theme.name ? "swatch swatch--active" : "swatch"}
              style={{ background: theme.bg, color: theme.fg }}
              aria-label={t(`theme.${theme.name}`)}
              aria-pressed={settings.theme === theme.name}
              onClick={() => onChange({ theme: theme.name as ThemeName })}
            >
              <span className="swatch__line" aria-hidden="true" />
              <span className="swatch__line" aria-hidden="true" />
              <span className="swatch__line" aria-hidden="true" />
            </button>
          ))}
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">{t("appearance.textSize")}</h3>
        <div className="reader-stepper">
          <button
            type="button"
            className="icon-button"
            aria-label={t("appearance.decreaseText")}
            onClick={() => onChange({ fontSize: Math.max(12, settings.fontSize - 1) })}
          >
            A−
          </button>
          <span className="reader-stepper__value">{settings.fontSize}</span>
          <button
            type="button"
            className="icon-button"
            aria-label={t("appearance.increaseText")}
            onClick={() => onChange({ fontSize: Math.min(32, settings.fontSize + 1) })}
          >
            A+
          </button>
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">{t("appearance.lineSpacing")}</h3>
        <div className="reader-stepper">
          <button
            type="button"
            className="icon-button"
            aria-label={t("appearance.decreaseLine")}
            onClick={() =>
              onChange({
                lineHeight: Math.max(1.2, Number((settings.lineHeight - 0.1).toFixed(1))),
              })
            }
          >
            −
          </button>
          <span className="reader-stepper__value">{settings.lineHeight.toFixed(1)}</span>
          <button
            type="button"
            className="icon-button"
            aria-label={t("appearance.increaseLine")}
            onClick={() =>
              onChange({
                lineHeight: Math.min(2.4, Number((settings.lineHeight + 0.1).toFixed(1))),
              })
            }
          >
            +
          </button>
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">{t("appearance.margins")}</h3>
        <div className="segmented segmented--fill">
          {MARGINS.map((option) => (
            <button
              key={option.value}
              type="button"
              className={
                settings.margins === option.value
                  ? "segmented__item segmented__item--active"
                  : "segmented__item"
              }
              aria-pressed={settings.margins === option.value}
              onClick={() => onChange({ margins: option.value })}
            >
              {t(option.labelKey)}
            </button>
          ))}
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">{t("appearance.columns")}</h3>
        <div className="segmented segmented--fill">
          {COLUMNS.map((option) => {
            const disabled = option.value === 2 && !canDouble;
            return (
              <button
                key={option.value}
                type="button"
                className={
                  effectiveColumns === option.value
                    ? "segmented__item segmented__item--active"
                    : "segmented__item"
                }
                aria-pressed={effectiveColumns === option.value}
                disabled={disabled}
                title={disabled ? t("appearance.doubleNeedsWidth") : undefined}
                onClick={() => onChange({ columns: option.value })}
              >
                {t(option.labelKey)}
              </button>
            );
          })}
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">{t("appearance.font")}</h3>
        <div className="segmented segmented--fill">
          {FONTS.map((option) => (
            <button
              key={option.value}
              type="button"
              className={
                settings.fontFamily === option.value
                  ? "segmented__item segmented__item--active"
                  : "segmented__item"
              }
              aria-pressed={settings.fontFamily === option.value}
              onClick={() => onChange({ fontFamily: option.value })}
            >
              {t(option.labelKey)}
            </button>
          ))}
        </div>
      </section>

      <button type="button" className="appearance__reset" onClick={onReset}>
        {t("appearance.reset")}
      </button>
    </div>
  );
}
