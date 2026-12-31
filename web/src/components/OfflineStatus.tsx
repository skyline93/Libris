import * as Dialog from "@radix-ui/react-dialog";
import type { TFunction } from "i18next";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  describeOp,
  discardOp,
  flushOutbox,
  type OutboxOp,
  retryOp,
  useOutbox,
} from "../store/outbox";

function statusLabel(online: boolean, pending: number, failed: number, t: TFunction): string {
  if (failed > 0) {
    return t("sync.failed", { count: failed });
  }
  if (!online) {
    return pending > 0 ? t("sync.offlinePending", { count: pending }) : t("sync.offline");
  }
  if (pending > 0) {
    return t("sync.syncing", { count: pending });
  }
  return t("sync.online");
}

function hasSeq(op: OutboxOp): op is OutboxOp & { seq: number } {
  return op.seq !== undefined;
}

/** Sidebar footer indicator of connectivity and the offline write queue. */
export function OfflineStatus() {
  const { t } = useTranslation();
  const online = useOutbox((state) => state.online);
  const ops = useOutbox((state) => state.ops);
  const [open, setOpen] = useState(false);
  const pending = ops.filter((op) => !op.dead);
  const failed = ops.filter((op) => op.dead);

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
        <span className="sidebar__label">
          {statusLabel(online, pending.length, failed.length, t)}
        </span>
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

            {failed.length > 0 && (
              <section className="sync-dialog__section">
                <h3 className="sync-dialog__heading">{t("sync.needsAttention")}</h3>
                <ul className="sync-dialog__list">
                  {failed.filter(hasSeq).map((op) => (
                    <li key={op.seq} className="sync-dialog__item">
                      <div className="sync-dialog__text">
                        <span>{describeOp(op, t)}</span>
                        <span className="sync-dialog__error">{t("sync.opFailed")}</span>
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
                  <button type="button" className="button" onClick={() => void flushOutbox()}>
                    {t("sync.now")}
                  </button>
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
