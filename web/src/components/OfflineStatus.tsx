import * as Dialog from "@radix-ui/react-dialog";
import type { TFunction } from "i18next";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  describeOp,
  discardOp,
  flushOutbox,
  type OutboxOp,
  retryOp,
  useOutbox,
} from "../store/outbox";
import { type SyncStatus, syncStatus } from "../store/syncStatus";

function statusLabel(status: SyncStatus, t: TFunction): string {
  return t(status.key, { count: status.count });
}

function hasSeq(op: OutboxOp): op is OutboxOp & { seq: number } {
  return op.seq !== undefined;
}

/** Sidebar footer indicator of connectivity and the offline write queue. */
export function OfflineStatus() {
  const { t } = useTranslation();
  const online = useOutbox((state) => state.online);
  const ops = useOutbox((state) => state.ops);
  const syncing = useOutbox((state) => state.syncing);
  const nextRetryAt = useOutbox((state) => state.nextRetryAt);
  const lastError = useOutbox((state) => state.lastError);
  const [open, setOpen] = useState(false);
  const [now, setNow] = useState(() => Date.now());
  const pending = ops.filter((op) => !op.dead);
  const failed = ops.filter((op) => op.dead);

  // Tick while the dialog is open so the retry countdown stays current.
  useEffect(() => {
    if (!open) {
      return;
    }
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1_000);
    return () => window.clearInterval(timer);
  }, [open]);

  const status = syncStatus({
    online,
    pending: pending.length,
    failed: failed.length,
    syncing,
    nextRetryAt,
    now,
  });
  // The pending section counts down independently of the failed operations.
  const pendingStatus = syncStatus({
    online,
    pending: pending.length,
    failed: 0,
    syncing,
    nextRetryAt,
    now,
  });

  return (
    <>
      <button
        type="button"
        className="sidebar__status"
        title={t("sync.title")}
        onClick={() => setOpen(true)}
      >
        <span
          className={online ? "status-dot status-dot--online" : "status-dot status-dot--offline"}
          aria-hidden="true"
        />
        <span className="sidebar__label">{statusLabel(status, t)}</span>
      </button>

      <Dialog.Root open={open} onOpenChange={setOpen}>
        <Dialog.Portal>
          <Dialog.Overlay className="ui-dialog__overlay" />
          <Dialog.Content className="ui-dialog__content sync-dialog">
            <Dialog.Title className="ui-dialog__title">{t("sync.title")}</Dialog.Title>
            <Dialog.Description className="ui-dialog__description">
              {online ? t("sync.connected") : t("sync.offlineBody")}
            </Dialog.Description>

            {ops.length === 0 && <p className="sync-dialog__empty">{t("sync.everything")}</p>}

            {pending.length > 0 && lastError && (
              <p className="sync-dialog__error">{t("sync.lastError", { message: lastError })}</p>
            )}

            {failed.length > 0 && (
              <section className="sync-dialog__section">
                <h3 className="sync-dialog__heading">{t("sync.needsAttention")}</h3>
                <ul className="sync-dialog__list">
                  {failed.filter(hasSeq).map((op) => (
                    <li key={op.seq} className="sync-dialog__item">
                      <div className="sync-dialog__text">
                        <span>{describeOp(op, t)}</span>
                        <span className="sync-dialog__error">{op.error ?? t("sync.opFailed")}</span>
                      </div>
                      <div className="sync-dialog__actions">
                        <button
                          type="button"
                          className="button--plain"
                          onClick={() => void retryOp(op.seq)}
                        >
                          {t("sync.retry")}
                        </button>
                        <button
                          type="button"
                          className="button--plain button--danger-text"
                          onClick={() => void discardOp(op.seq)}
                        >
                          {t("sync.discard")}
                        </button>
                      </div>
                    </li>
                  ))}
                </ul>
              </section>
            )}

            {pending.length > 0 && (
              <section className="sync-dialog__section">
                <h3 className="sync-dialog__heading">{t("sync.waiting")}</h3>
                <ul className="sync-dialog__list">
                  {pending.filter(hasSeq).map((op) => (
                    <li key={op.seq} className="sync-dialog__item">
                      <span>{describeOp(op, t)}</span>
                    </li>
                  ))}
                </ul>
                {online && (
                  <>
                    {pendingStatus.key === "sync.retrying" &&
                      pendingStatus.retryInSec !== undefined && (
                        <p className="sync-dialog__hint">
                          {t("sync.nextRetry", { seconds: pendingStatus.retryInSec })}
                        </p>
                      )}
                    <button
                      type="button"
                      className="button"
                      onClick={() => void flushOutbox({ force: true })}
                    >
                      {t("sync.now")}
                    </button>
                  </>
                )}
              </section>
            )}

            <div className="ui-dialog__actions">
              <Dialog.Close asChild>
                <button type="button" className="button">
                  {t("common.done")}
                </button>
              </Dialog.Close>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </>
  );
}
