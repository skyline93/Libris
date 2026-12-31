import * as Dialog from "@radix-ui/react-dialog";
import { useState } from "react";
import {
  describeOp,
  discardOp,
  flushOutbox,
  type OutboxOp,
  retryOp,
  useOutbox,
} from "../store/outbox";

function statusLabel(online: boolean, pending: number, failed: number): string {
  if (failed > 0) {
    return `${failed} failed to sync`;
  }
  if (!online) {
    return pending > 0 ? `Offline · ${pending} to sync` : "Offline";
  }
  if (pending > 0) {
    return `Syncing · ${pending} to sync`;
  }
  return "Online";
}

function hasSeq(op: OutboxOp): op is OutboxOp & { seq: number } {
  return op.seq !== undefined;
}

/** Sidebar footer indicator of connectivity and the offline write queue. */
export function OfflineStatus() {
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
        title="Sync status"
        onClick={() => setOpen(true)}
      >
        <span
          className={online ? "status-dot status-dot--online" : "status-dot status-dot--offline"}
          aria-hidden="true"
        />
        <span className="sidebar__label">{statusLabel(online, pending.length, failed.length)}</span>
      </button>

      <Dialog.Root open={open} onOpenChange={setOpen}>
        <Dialog.Portal>
          <Dialog.Overlay className="ui-dialog__overlay" />
          <Dialog.Content className="ui-dialog__content sync-dialog">
            <Dialog.Title className="ui-dialog__title">Sync Status</Dialog.Title>
            <Dialog.Description className="ui-dialog__description">
              {online
                ? "Connected to the server."
                : "You’re offline. Changes are saved in this browser and sent when the connection returns."}
            </Dialog.Description>

            {ops.length === 0 && <p className="sync-dialog__empty">Everything is synced.</p>}

            {failed.length > 0 && (
              <section className="sync-dialog__section">
                <h3 className="sync-dialog__heading">Needs attention</h3>
                <ul className="sync-dialog__list">
                  {failed.filter(hasSeq).map((op) => (
                    <li key={op.seq} className="sync-dialog__item">
                      <div className="sync-dialog__text">
                        <span>{describeOp(op)}</span>
                        {op.error && <span className="sync-dialog__error">{op.error}</span>}
                      </div>
                      <div className="sync-dialog__actions">
                        <button
                          type="button"
                          className="button--plain"
                          onClick={() => void retryOp(op.seq)}
                        >
                          Retry
                        </button>
                        <button
                          type="button"
                          className="button--plain button--danger-text"
                          onClick={() => void discardOp(op.seq)}
                        >
                          Discard
                        </button>
                      </div>
                    </li>
                  ))}
                </ul>
              </section>
            )}

            {pending.length > 0 && (
              <section className="sync-dialog__section">
                <h3 className="sync-dialog__heading">Waiting to sync</h3>
                <ul className="sync-dialog__list">
                  {pending.filter(hasSeq).map((op) => (
                    <li key={op.seq} className="sync-dialog__item">
                      <span>{describeOp(op)}</span>
                    </li>
                  ))}
                </ul>
                {online && (
                  <button type="button" className="button" onClick={() => void flushOutbox()}>
                    Sync Now
                  </button>
                )}
              </section>
            )}

            <div className="ui-dialog__actions">
              <Dialog.Close asChild>
                <button type="button" className="button">
                  Done
                </button>
              </Dialog.Close>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </>
  );
}
