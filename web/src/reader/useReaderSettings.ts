/** Reader appearance: server defaults, per-book overrides and local edits. */

import { useCallback, useMemo, useState } from "react";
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

  const serverReader = settingsQuery.data?.reader;
  const serverSettings = useMemo(
    () => (serverReader ? mergeReaderSettings(DEFAULT_SETTINGS, serverReader) : null),
    [serverReader],
  );
  const baseSettings = serverSettings ?? storedSettings;
  const settings = useMemo(
    () =>
      sessionSettings ?? (overrides ? mergeReaderSettings(baseSettings, overrides) : baseSettings),
    [sessionSettings, overrides, baseSettings],
  );

  const patchSettings = useCallback(
    (patch: Partial<ReaderSettings>) => {
      const next = { ...settings, ...patch };
      setSessionSettings(next);
      saveSettings(next);
      void saveUserSettings({
        daily_goal_minutes: settingsQuery.data?.daily_goal_minutes ?? 30,
        reader: next,
      });
    },
    [settings, settingsQuery.data?.daily_goal_minutes],
  );

  return { settings, patchSettings };
}
