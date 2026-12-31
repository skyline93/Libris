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

const MARGINS: { value: MarginSize; label: string }[] = [
  { value: "narrow", label: "Narrow" },
  { value: "medium", label: "Medium" },
  { value: "wide", label: "Wide" },
];

const FONTS: { value: FontFamily; label: string }[] = [
  { value: "publisher", label: "Publisher" },
  { value: "serif", label: "Serif" },
];

const COLUMNS: { value: ColumnCount; label: string }[] = [
  { value: 1, label: "Single" },
  { value: 2, label: "Double" },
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
  return (
    <div>
      <section>
        <h3 className="appearance__label">Apply to</h3>
        <div className="segmented segmented--fill">
          <button
            type="button"
            className={
              scope === "global" ? "segmented__item segmented__item--active" : "segmented__item"
            }
            aria-pressed={scope === "global"}
            onClick={() => onScopeChange("global")}
          >
            All books
          </button>
          <button
            type="button"
            className={
              scope === "book" ? "segmented__item segmented__item--active" : "segmented__item"
            }
            aria-pressed={scope === "book"}
            onClick={() => onScopeChange("book")}
          >
            This book
          </button>
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">Theme</h3>
        <div className="swatches">
          {themeOptions().map((theme) => (
            <button
              key={theme.name}
              type="button"
              className={settings.theme === theme.name ? "swatch swatch--active" : "swatch"}
              style={{ background: theme.bg, color: theme.fg }}
              aria-label={theme.label}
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
        <h3 className="appearance__label">Text Size</h3>
        <div className="reader-stepper">
          <button
            type="button"
            className="icon-button"
            aria-label="Decrease text size"
            onClick={() => onChange({ fontSize: Math.max(12, settings.fontSize - 1) })}
          >
            A−
          </button>
          <span className="reader-stepper__value">{settings.fontSize}</span>
          <button
            type="button"
            className="icon-button"
            aria-label="Increase text size"
            onClick={() => onChange({ fontSize: Math.min(32, settings.fontSize + 1) })}
          >
            A+
          </button>
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">Line Spacing</h3>
        <div className="reader-stepper">
          <button
            type="button"
            className="icon-button"
            aria-label="Decrease line spacing"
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
            aria-label="Increase line spacing"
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
        <h3 className="appearance__label">Margins</h3>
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
              {option.label}
            </button>
          ))}
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">Columns</h3>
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
                title={disabled ? "Two columns need a wider screen" : undefined}
                onClick={() => onChange({ columns: option.value })}
              >
                {option.label}
              </button>
            );
          })}
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">Font</h3>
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
              {option.label}
            </button>
          ))}
        </div>
      </section>

      <button type="button" className="appearance__reset" onClick={onReset}>
        Reset to defaults
      </button>
    </div>
  );
}
