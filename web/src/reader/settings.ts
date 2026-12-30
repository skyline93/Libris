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

/** Wide margins mean a narrower text column. */
const MEASURES: Record<MarginSize, number> = { narrow: 720, medium: 640, wide: 560 };

const STORAGE_KEY = "libris.reader.settings";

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
    const saved = { ...DEFAULT_SETTINGS, ...(JSON.parse(raw) as Partial<ReaderSettings>) };
    // Older saves predate columns, and storage can be edited by hand.
    return { ...saved, columns: saved.columns === 1 ? 1 : 2 };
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
