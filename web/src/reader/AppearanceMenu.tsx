import type { MarginSize, ReaderSettings, ThemeName } from "./settings";
import { marginPixels, themeOptions } from "./settings";

interface AppearanceMenuProps {
  settings: ReaderSettings;
  onChange: (patch: Partial<ReaderSettings>) => void;
  onClose: () => void;
}

const MARGIN_OPTIONS: MarginSize[] = ["narrow", "medium", "wide"];

export function AppearanceMenu({ settings, onChange, onClose }: AppearanceMenuProps) {
  const update = (patch: Partial<ReaderSettings>) => onChange(patch);

  return (
    <div className="panel panel--right" role="dialog" aria-label="Appearance">
      <header className="panel__header">
        <h2 className="panel__title">Appearance</h2>
        <button type="button" className="icon-button" aria-label="Close" onClick={onClose}>
          ×
        </button>
      </header>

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
              onClick={() => update({ theme: theme.name as ThemeName })}
            >
              Aa
            </button>
          ))}
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">Font size</h3>
        <div className="stepper">
          <button
            type="button"
            className="icon-button"
            aria-label="Decrease font size"
            onClick={() => update({ fontSize: Math.max(12, settings.fontSize - 1) })}
          >
            A−
          </button>
          <span className="stepper__value">{settings.fontSize}</span>
          <button
            type="button"
            className="icon-button"
            aria-label="Increase font size"
            onClick={() => update({ fontSize: Math.min(32, settings.fontSize + 1) })}
          >
            A+
          </button>
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">Line spacing</h3>
        <div className="stepper">
          <button
            type="button"
            className="icon-button"
            aria-label="Decrease line spacing"
            onClick={() =>
              update({ lineHeight: Math.max(1.2, Number((settings.lineHeight - 0.1).toFixed(1))) })
            }
          >
            −
          </button>
          <span className="stepper__value">{settings.lineHeight.toFixed(1)}</span>
          <button
            type="button"
            className="icon-button"
            aria-label="Increase line spacing"
            onClick={() =>
              update({ lineHeight: Math.min(2.4, Number((settings.lineHeight + 0.1).toFixed(1))) })
            }
          >
            +
          </button>
        </div>
      </section>

      <section className="appearance__section">
        <h3 className="appearance__label">Margins</h3>
        <div className="segmented">
          {MARGIN_OPTIONS.map((size) => (
            <button
              key={size}
              type="button"
              className={
                settings.margins === size
                  ? "segmented__item segmented__item--active"
                  : "segmented__item"
              }
              onClick={() => update({ margins: size })}
            >
              {size} ({marginPixels(size)})
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}
