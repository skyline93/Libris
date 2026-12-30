import type { ColumnCount, FontFamily, MarginSize, ReaderSettings, ThemeName } from "./settings";
import { themeOptions } from "./settings";

interface AppearanceMenuProps {
  settings: ReaderSettings;
  onChange: (patch: Partial<ReaderSettings>) => void;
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

export function AppearanceMenu({ settings, onChange }: AppearanceMenuProps) {
  return (
    <div>
      <section>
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
          {COLUMNS.map((option) => (
            <button
              key={option.value}
              type="button"
              className={
                settings.columns === option.value
                  ? "segmented__item segmented__item--active"
                  : "segmented__item"
              }
              aria-pressed={settings.columns === option.value}
              onClick={() => onChange({ columns: option.value })}
            >
              {option.label}
            </button>
          ))}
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
    </div>
  );
}
