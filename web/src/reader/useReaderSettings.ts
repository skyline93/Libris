/** Reader appearance: server defaults, per-book overrides and local edits. */

import { useState } from "react";
import { useSettings } from "../api/queries";
import { saveUserSettings } from "../store/mutations";
import {
  DEFAULT_SETTINGS,
  loadSettings,
  mergeReaderSettings,
  type ReaderSettings,
  saveSettings,
} from "./settings";

export function useReaderSettings(overrides: Record<string, unknown> | null | undefined) {
  const settingsQuery = useSettings();
  const [storedSettings] = useState<ReaderSettings>(loadSettings);
  const [sessionSettings, setSessionSettings] = useState<ReaderSettings | null>(null);

  const serverSettings = settingsQuery.data?.reader
    ? mergeReaderSettings(DEFAULT_SETTINGS, settingsQuery.data.reader)
    : null;
  const baseSettings = serverSettings ?? storedSettings;
  const settings =
    sessionSettings ?? (overrides ? mergeReaderSettings(baseSettings, overrides) : baseSettings);

  const patchSettings = (patch: Partial<ReaderSettings>) => {
    const next = { ...settings, ...patch };
    setSessionSettings(next);
    saveSettings(next);
    void saveUserSettings({
      daily_goal_minutes: settingsQuery.data?.daily_goal_minutes ?? 30,
      reader: next,
    });
  };

  return { settings, patchSettings };
}
