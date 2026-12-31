import { useCallback, useEffect, useState } from "react";
import { ConfirmDialog } from "../components/ConfirmDialog";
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
      pushNotice(cause instanceof Error ? cause.message : "Couldn’t clear the automatic cache.");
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
      pushNotice(cause instanceof Error ? cause.message : "Couldn’t remove the offline pins.");
    } finally {
      setBusy(false);
    }
  };

  const pinnedCount = info?.pinnedCount ?? pinCount;

  return (
    <>
      <section className="list__group">
        <h2 className="list__heading">Offline Storage</h2>
        <div className="list__box">
          <div className="list__row">
            <span className="list__label">Pinned books</span>
            <span className="list__value">
              {info ? `${pinnedCount} · ${formatBytes(info.pinnedBytes)}` : "…"}
            </span>
          </div>
          <div className="list__row">
            <span className="list__label">Automatic cache</span>
            <span className="list__value">{info ? formatBytes(info.autoBytes) : "…"}</span>
          </div>
          <div className="list__row">
            <span className="list__label">Browser storage</span>
            <span className="list__value">
              {info?.persisted === true
                ? "Protected from automatic cleanup"
                : info?.persisted === false
                  ? "May be cleared when space runs low"
                  : "Unknown"}
            </span>
          </div>
          <div className="offline-storage__actions">
            <button
              type="button"
              className="button"
              disabled={busy || !info || info.autoBytes === 0}
              onClick={() => void clearAuto()}
            >
              Clear Automatic Cache
            </button>
            <button
              type="button"
              className="button"
              disabled={busy || pinnedCount === 0}
              onClick={() => setConfirming(true)}
            >
              Unpin All Books
            </button>
          </div>
        </div>
      </section>

      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title="Remove all offline pins?"
        description="Pinned books will stay in your library, but they will need a connection to open again."
        confirmLabel="Unpin All"
        busy={busy}
        onConfirm={() => void unpinEverything()}
      />
    </>
  );
}
