/** Reader appearance: server defaults, per-book overrides and local edits. */

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useSettings } from "../api/queries";
import { patchBook, saveUserSettings } from "../store/mutations";
import {
  DEFAULT_SETTINGS,
  loadSettings,
  mergeReaderSettings,
  type ReaderSettings,
  saveSettings,
} from "./settings";

export type SettingsScope = "global" | "book";

export function useReaderSettings(
  bookId: string,
  overrides: Record<string, unknown> | null | undefined,
) {
  const settingsQuery = useSettings();
  const [storedSettings] = useState<ReaderSettings>(loadSettings);
  const [sessionSettings, setSessionSettings] = useState<ReaderSettings | null>(null);
  const [scope, setScope] = useState<SettingsScope>("global");
  const inferredScope = useRef(false);

  useEffect(() => {
    if (!inferredScope.current && overrides) {
      inferredScope.current = true;
      setScope("book");
    }
  }, [overrides]);

  const serverReader = settingsQuery.data?.reader;
  const serverSettings = useMemo(
    () => (serverReader ? mergeReaderSettings(DEFAULT_SETTINGS, serverReader) : null),
    [serverReader],
  );
  const baseSettings = serverSettings ?? storedSettings;
  const bookSettings = useMemo(
    () => (overrides ? mergeReaderSettings(baseSettings, overrides) : baseSettings),
    [baseSettings, overrides],
  );
  const settings = sessionSettings ?? bookSettings;
  const dailyGoal = settingsQuery.data?.daily_goal_minutes;

  const persist = useCallback(
    (next: ReaderSettings) => {
      setSessionSettings(next);
      saveSettings(next);
      if (scope === "book") {
        void patchBook(bookId, { reader_overrides: next });
        return;
      }
      if (overrides) {
        void patchBook(bookId, { reader_overrides: {} });
      }
      if (dailyGoal === undefined) {
        return;
      }
      void saveUserSettings({ daily_goal_minutes: dailyGoal, reader: next });
    },
    [bookId, dailyGoal, overrides, scope],
  );

  const patchSettings = useCallback(
    (patch: Partial<ReaderSettings>) => {
      persist({ ...settings, ...patch });
    },
    [persist, settings],
  );

  const resetSettings = useCallback(() => {
    setSessionSettings(DEFAULT_SETTINGS);
    saveSettings(DEFAULT_SETTINGS);
    void patchBook(bookId, { reader_overrides: {} });
    if (dailyGoal !== undefined) {
      void saveUserSettings({ daily_goal_minutes: dailyGoal, reader: DEFAULT_SETTINGS });
    }
  }, [bookId, dailyGoal]);

  return { settings, patchSettings, resetSettings, scope, setScope };
}
