import * as Dialog from "@radix-ui/react-dialog";
import { useTranslation } from "react-i18next";

interface ConfirmDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description: string;
  confirmLabel?: string;
  busy?: boolean;
  error?: string | null;
  onConfirm: () => void;
}

export function ConfirmDialog({
  open,
  onOpenChange,
  title,
  description,
  confirmLabel,
  busy = false,
  error = null,
  onConfirm,
}: ConfirmDialogProps) {
  const { t } = useTranslation();
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="ui-dialog__overlay" />
        <Dialog.Content className="ui-dialog__content">
          <Dialog.Title className="ui-dialog__title">{title}</Dialog.Title>
          <Dialog.Description className="ui-dialog__description">{description}</Dialog.Description>
          {error && (
            <p className="status status--error" role="alert">
              {error}
            </p>
          )}
          <div className="ui-dialog__actions">
            <Dialog.Close asChild>
              <button type="button" className="button">
                {t("common.cancel")}
              </button>
            </Dialog.Close>
            <button
              type="button"
              className="button button--danger"
              disabled={busy}
              onClick={onConfirm}
            >
              {confirmLabel ?? t("common.remove")}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
