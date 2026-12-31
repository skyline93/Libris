import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./en";
import zhCN from "./zh-CN";

const STORAGE_KEY = "libris.locale";
export const SUPPORTED_LOCALES = ["en", "zh-CN"] as const;
const RTL_LANGUAGES = new Set(["ar", "fa", "he", "ur"]);

function preferredLocale(): string {
  if (typeof window === "undefined") {
    return "en";
  }
  const stored = window.localStorage.getItem(STORAGE_KEY);
  if (stored) {
    return stored;
  }
  return navigator.language.toLowerCase().startsWith("zh") ? "zh-CN" : "en";
}

function applyDocumentLanguage(language: string) {
  if (typeof document === "undefined") {
    return;
  }
  document.documentElement.lang = language;
  document.documentElement.dir = RTL_LANGUAGES.has(language.split("-")[0] ?? "") ? "rtl" : "ltr";
}

void i18n.use(initReactI18next).init({
  resources: {
    en: { translation: en },
    "zh-CN": { translation: zhCN },
  },
  lng: preferredLocale(),
  fallbackLng: "en",
  interpolation: { escapeValue: false },
  returnNull: false,
});

i18n.on("languageChanged", applyDocumentLanguage);
applyDocumentLanguage(i18n.language);

export function setLocale(locale: string): Promise<unknown> {
  if (!SUPPORTED_LOCALES.includes(locale as (typeof SUPPORTED_LOCALES)[number])) {
    return Promise.resolve();
  }
  window.localStorage.setItem(STORAGE_KEY, locale);
  return i18n.changeLanguage(locale);
}

export function currentLocale(): string {
  return i18n.language;
}

export default i18n;
