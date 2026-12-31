/** Reader appearance settings and the CSS they produce. */

export type ThemeName = "paper" | "sepia" | "gray" | "night";
export type MarginSize = "narrow" | "medium" | "wide";
export type FontFamily = "publisher" | "serif";
/** Columns per spread on a wide screen. */
export type ColumnCount = 1 | 2;

export interface ReaderSettings {
  fontSize: number;
  lineHeight: number;
  theme: ThemeName;
  margins: MarginSize;
  fontFamily: FontFamily;
  columns: ColumnCount;
}

export const DEFAULT_SETTINGS: ReaderSettings = {
  fontSize: 18,
  lineHeight: 1.6,
  theme: "paper",
  margins: "medium",
  fontFamily: "publisher",
  columns: 2,
};

const THEMES: Record<ThemeName, { fg: string; bg: string; link: string; label: string }> = {
  paper: { fg: "#1c1c1e", bg: "#ffffff", link: "#007aff", label: "Paper" },
  sepia: { fg: "#3a2e1f", bg: "#fbf0d9", link: "#8a5a00", label: "Sepia" },
  gray: { fg: "#e5e5e7", bg: "#5c5c5f", link: "#a6c8ff", label: "Gray" },
  night: { fg: "#b5b5ba", bg: "#000000", link: "#0a84ff", label: "Night" },
};

/** Wide margins mean a narrower text column on wide screens. */
const MEASURES: Record<MarginSize, number> = { narrow: 720, medium: 640, wide: 560 };

/** On narrow screens the measure is wider than the viewport, so margins inset the stage. */
const INSETS: Record<MarginSize, number> = { narrow: 6, medium: 20, wide: 36 };

const STORAGE_KEY = "libris.reader.settings";

const THEME_NAMES: ThemeName[] = ["paper", "sepia", "gray", "night"];
const MARGIN_SIZES: MarginSize[] = ["narrow", "medium", "wide"];
const FONT_FAMILIES: FontFamily[] = ["publisher", "serif"];

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

/** Merge valid reader settings from an untrusted source over `base`. */
export function mergeReaderSettings(base: ReaderSettings, value: unknown): ReaderSettings {
  if (!value || typeof value !== "object") {
    return base;
  }
  const raw = value as Partial<ReaderSettings>;
  const next: ReaderSettings = { ...base };
  if (typeof raw.fontSize === "number" && Number.isFinite(raw.fontSize)) {
    next.fontSize = clamp(Math.round(raw.fontSize), 12, 32);
  }
  if (typeof raw.lineHeight === "number" && Number.isFinite(raw.lineHeight)) {
    next.lineHeight = clamp(Number(raw.lineHeight.toFixed(1)), 1.2, 2.4);
  }
  if (raw.theme && THEME_NAMES.includes(raw.theme)) {
    next.theme = raw.theme;
  }
  if (raw.margins && MARGIN_SIZES.includes(raw.margins)) {
    next.margins = raw.margins;
  }
  if (raw.fontFamily && FONT_FAMILIES.includes(raw.fontFamily)) {
    next.fontFamily = raw.fontFamily;
  }
  if (raw.columns === 1 || raw.columns === 2) {
    next.columns = raw.columns;
  }
  return next;
}

export function themeColors(theme: ThemeName) {
  return THEMES[theme];
}

export function themeOptions() {
  return Object.entries(THEMES).map(([name, value]) => ({ name: name as ThemeName, ...value }));
}

/** The paginator's maximum inline size for the chosen margins. */
export function marginWidth(margins: MarginSize) {
  return MEASURES[margins];
}

/** The horizontal page inset used on screens narrower than the measure. */
export function marginInset(margins: MarginSize) {
  return INSETS[margins];
}

/**
 * Below this width two columns would be too narrow to read comfortably, so the
 * reader falls back to one regardless of the preference. It is the point where
 * each of the two columns in a spread still gets roughly 480px.
 */
export const MIN_TWO_COLUMN_WIDTH = 1040;

/** The columns to render at the current stage width. */
export function resolveColumns(settings: ReaderSettings, width: number): ColumnCount {
  return settings.columns === 2 && width >= MIN_TWO_COLUMN_WIDTH ? 2 : 1;
}

export function loadSettings(): ReaderSettings {
  const raw = window.localStorage.getItem(STORAGE_KEY);
  if (!raw) {
    return DEFAULT_SETTINGS;
  }
  try {
    // Older saves predate columns, and storage can be edited by hand.
    return mergeReaderSettings(DEFAULT_SETTINGS, JSON.parse(raw) as unknown);
  } catch {
    return DEFAULT_SETTINGS;
  }
}

export function saveSettings(settings: ReaderSettings) {
  window.localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
}

const SERIF_STACK = 'ui-serif, "New York", "Songti SC", Georgia, serif';

/** CSS text injected into every chapter document by foliate-js. */
export function readerCss(settings: ReaderSettings): string {
  const theme = THEMES[settings.theme];
  const serif = settings.fontFamily === "serif";

  return `
    @namespace epub "http://www.idpf.org/2007/ops";
    html {
      color-scheme: ${settings.theme === "night" || settings.theme === "gray" ? "dark" : "light"};
      color: ${theme.fg};
      background: ${theme.bg};
    }
    body {
      color: ${theme.fg};
      background: ${theme.bg};
      font-size: ${settings.fontSize}px;
      line-height: ${settings.lineHeight};
    }
    p, li, blockquote, dd {
      line-height: ${settings.lineHeight};
      text-align: justify;
      -webkit-hyphens: auto;
      hyphens: auto;
      hanging-punctuation: allow-end last;
      widows: 2;
    }
    ${
      serif
        ? `p, li, blockquote, dd, h1, h2, h3, h4, h5, h6 {
             font-family: ${SERIF_STACK} !important;
           }`
        : ""
    }
    [align="left"] { text-align: left; }
    [align="right"] { text-align: right; }
    [align="center"] { text-align: center; }
    [align="justify"] { text-align: justify; }
    a:link, a:visited { color: ${theme.link}; }
    pre { white-space: pre-wrap !important; }
    img, svg { max-width: 100% !important; height: auto !important; }
  `;
}
