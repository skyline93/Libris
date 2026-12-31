import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { errorText } from "../i18n/errors";
import { formatBytes } from "../lib/format";
import { pushNotice } from "../store/notices";
import {
  clearAutoCache,
  getOfflineStorageInfo,
  type OfflineStorageInfo,
  unpinAll,
  usePinsStore,
} from "../store/pins";

/** Settings section: pinned books, automatic cache and cleanup actions. */
export function OfflineStorage() {
  const { t } = useTranslation();
  const pinCount = usePinsStore((state) => Object.keys(state.pins).length);
  const [info, setInfo] = useState<OfflineStorageInfo | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setInfo(await getOfflineStorageInfo());
    } catch {
      setInfo(null);
    }
  }, []);

  // biome-ignore lint/correctness/useExhaustiveDependencies: refresh when pins change elsewhere
  useEffect(() => {
    void refresh();
  }, [refresh, pinCount]);

  const clearAuto = async () => {
    setBusy(true);
    try {
      await clearAutoCache();
      await refresh();
    } catch (cause) {
      pushNotice(cause instanceof Error ? errorText(cause, t) : t("settings.clearAutoError"));
    } finally {
      setBusy(false);
    }
  };

  const unpinEverything = async () => {
    setBusy(true);
    try {
      await unpinAll();
      setConfirming(false);
      await refresh();
    } catch (cause) {
      pushNotice(cause instanceof Error ? errorText(cause, t) : t("settings.unpinError"));
    } finally {
      setBusy(false);
    }
  };

  const pinnedCount = info?.pinnedCount ?? pinCount;

  return (
    <>
      <section className="list__group">
        <h2 className="list__heading">{t("settings.offlineStorage")}</h2>
        <div className="list__box">
          <div className="list__row">
            <span className="list__label">{t("settings.pinnedBooks")}</span>
            <span className="list__value">
              {info
                ? `${pinnedCount} · ${formatBytes(info.pinnedBytes)}`
                : t("common.loadingShort")}
            </span>
          </div>
          <div className="list__row">
            <span className="list__label">{t("settings.automaticCache")}</span>
            <span className="list__value">
              {info ? formatBytes(info.autoBytes) : t("common.loadingShort")}
            </span>
          </div>
          <div className="list__row">
            <span className="list__label">{t("settings.browserStorage")}</span>
            <span className="list__value">
              {info?.persisted === true
                ? t("settings.protected")
                : info?.persisted === false
                  ? t("settings.mayClear")
                  : t("common.unknown")}
            </span>
          </div>
          <div className="offline-storage__actions">
            <button
              type="button"
              className="button"
              disabled={busy || !info || info.autoBytes === 0}
              onClick={() => void clearAuto()}
            >
              {t("settings.clearAuto")}
            </button>
            <button
              type="button"
              className="button"
              disabled={busy || pinnedCount === 0}
              onClick={() => setConfirming(true)}
            >
              {t("settings.unpinAll")}
            </button>
          </div>
        </div>
      </section>

      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={t("settings.unpinTitle")}
        description={t("settings.unpinBody")}
        confirmLabel={t("settings.unpinConfirm")}
        busy={busy}
        onConfirm={() => void unpinEverything()}
      />
    </>
  );
}
