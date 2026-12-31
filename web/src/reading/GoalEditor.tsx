import * as Popover from "@radix-ui/react-popover";
import type { TFunction } from "i18next";
import type { ReactNode } from "react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useSaveSettings } from "../api/queries";
import { errorText } from "../i18n/errors";

interface GoalEditorProps {
  value: number;
  trigger: ReactNode;
}

const PRESETS = [15, 30, 45, 60];

function clamp(value: number): number {
  return Math.min(1440, Math.max(1, value));
}

function saveError(cause: unknown, t: TFunction): string {
  return errorText(cause, t);
}

export function GoalEditor({ value, trigger }: GoalEditorProps) {
  const { t } = useTranslation();
  const saveSettings = useSaveSettings();
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState(value);
  const [error, setError] = useState<string | null>(null);

  const change = (next: boolean) => {
    setOpen(next);
    if (next) {
      setDraft(value);
      setError(null);
    }
  };

  const save = () => {
    const minutes = clamp(draft);
    if (minutes === value) {
      setOpen(false);
      return;
    }
    setError(null);
    saveSettings.mutate(minutes, {
      onSuccess: () => setOpen(false),
      onError: (cause) => setError(saveError(cause, t)),
    });
  };

  return (
    <Popover.Root open={open} onOpenChange={change}>
      <Popover.Trigger asChild>{trigger}</Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          className="ui-popover goal-editor"
          align="end"
          sideOffset={8}
          collisionPadding={12}
        >
          <p className="goal-editor__title">{t("goal.editorTitle")}</p>
          <div className="goal-editor__stepper">
            <button
              type="button"
              className="icon-button"
              aria-label={t("goal.decrease")}
              onClick={() => setDraft((current) => clamp(current - 5))}
            >
              −
            </button>
            <span className="goal-editor__value" aria-live="polite">
              {draft} {t("goal.minShort")}
            </span>
            <button
              type="button"
              className="icon-button"
              aria-label={t("goal.increase")}
              onClick={() => setDraft((current) => clamp(current + 5))}
            >
              +
            </button>
          </div>
          <div className="goal-editor__presets">
            {PRESETS.map((minutes) => (
              <button
                key={minutes}
                type="button"
                className={
                  draft === minutes
                    ? "goal-editor__preset goal-editor__preset--active"
                    : "goal-editor__preset"
                }
                aria-pressed={draft === minutes}
                onClick={() => setDraft(minutes)}
              >
                {minutes}
              </button>
            ))}
          </div>
          {error && (
            <p className="goal-editor__error" role="alert">
              {error}
            </p>
          )}
          <div className="goal-editor__actions">
            <Popover.Close asChild>
              <button type="button" className="button">
                {t("common.cancel")}
              </button>
            </Popover.Close>
            <button
              type="button"
              className="button button--primary"
              disabled={saveSettings.isPending}
              onClick={save}
            >
              {t("common.save")}
            </button>
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
