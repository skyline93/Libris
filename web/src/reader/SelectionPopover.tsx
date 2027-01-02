import { type CSSProperties, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { HighlightColor } from "../api/client";
import { Icon } from "../components/Icon";
import { HIGHLIGHT_COLORS } from "./annotations";
import { usePanelDialog } from "./usePanelDialog";
import { usePopoverPosition } from "./usePopoverPosition";
import type { AnchorRect } from "./viewport-rect";

interface SelectionPopoverProps {
  anchor: AnchorRect;
  text: string;
  onCreate: (color: HighlightColor, note: string | null) => void;
  onAsk?: () => void;
  onDismiss: () => void;
}

export function SelectionPopover({
  anchor,
  text,
  onCreate,
  onAsk,
  onDismiss,
}: SelectionPopoverProps) {
  const { t } = useTranslation();
  const root = useRef<HTMLDivElement>(null);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const position = usePopoverPosition(root, anchor);
  const [composing, setComposing] = useState(false);
  const [note, setNote] = useState("");
  const [color, setColor] = useState<HighlightColor>("yellow");

  usePanelDialog(root, onDismiss);
  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      if (root.current && !root.current.contains(event.target as Node)) {
        onDismiss();
      }
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [onDismiss]);

  useEffect(() => {
    if (composing) {
      textarea.current?.focus();
    }
  }, [composing]);

  const submit = (next: HighlightColor) => {
    const trimmed = note.trim();
    onCreate(next, trimmed.length > 0 ? trimmed : null);
    setNote("");
    setComposing(false);
  };

  const style: CSSProperties = position
    ? ({
        left: position.left,
        top: position.top,
        "--arrow-x": `${position.arrowX}px`,
      } as CSSProperties)
    : { opacity: 0 };

  return (
    <div
      ref={root}
      className="selection"
      role="dialog"
      aria-modal="true"
      aria-label={t("selection.highlight")}
      tabIndex={-1}
      data-placement={position?.placement}
      style={style}
    >
      <div className="selection__colors">
        {HIGHLIGHT_COLORS.map((entry) => (
          <button
            key={entry.name}
            type="button"
            className={
              entry.name === "underline"
                ? "selection__dot selection__dot--underline"
                : "selection__dot"
            }
            style={entry.name === "underline" ? undefined : { background: entry.css }}
            aria-label={t(`selection.${entry.name}`)}
            aria-pressed={composing ? color === entry.name : undefined}
            onClick={() => {
              if (composing) {
                setColor(entry.name);
              } else {
                submit(entry.name);
              }
            }}
          />
        ))}
        {!composing && (
          <>
            <button
              type="button"
              className="selection__note-button"
              onClick={() => setComposing(true)}
            >
              <Icon name="note" size={13} />
              {t("selection.note")}
            </button>
            {onAsk && (
              <button type="button" className="selection__note-button" onClick={onAsk}>
                <Icon name="assistant" size={13} />
                {t("selection.ask")}
              </button>
            )}
            <button
              type="button"
              className="selection__note-button"
              onClick={() => void navigator.clipboard.writeText(text)}
            >
              {t("selection.copy")}
            </button>
            {typeof navigator.share === "function" && (
              <button
                type="button"
                className="selection__note-button"
                onClick={() => void navigator.share({ text })}
              >
                {t("selection.share")}
              </button>
            )}
          </>
        )}
      </div>

      {composing && (
        <div className="selection__composer">
          <textarea
            ref={textarea}
            className="selection__textarea"
            placeholder={t("selection.addNote")}
            aria-label={t("selection.note")}
            value={note}
            onChange={(event) => setNote(event.target.value)}
          />
          <div className="selection__actions">
            <button
              type="button"
              className="selection__button"
              onClick={() => {
                setComposing(false);
                setNote("");
              }}
            >
              {t("common.cancel")}
            </button>
            <button
              type="button"
              className="selection__button selection__button--primary"
              onClick={() => submit(color)}
            >
              {t("common.save")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
