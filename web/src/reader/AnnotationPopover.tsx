import { type CSSProperties, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Annotation, HighlightColor } from "../api/client";
import { Icon } from "../components/Icon";
import { HIGHLIGHT_COLORS } from "./annotations";
import { usePanelDialog } from "./usePanelDialog";
import { usePopoverPosition } from "./usePopoverPosition";
import type { AnchorRect } from "./viewport-rect";

interface AnnotationPopoverProps {
  annotation: Annotation;
  anchor: AnchorRect;
  onSave: (note: string | null, color: HighlightColor) => void;
  onDelete: () => void;
  onDismiss: () => void;
}

/** Edit an existing highlight: note, colour or delete. */
export function AnnotationPopover({
  annotation,
  anchor,
  onSave,
  onDelete,
  onDismiss,
}: AnnotationPopoverProps) {
  const { t } = useTranslation();
  const root = useRef<HTMLDivElement>(null);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const position = usePopoverPosition(root, anchor);
  const [note, setNote] = useState(annotation.note ?? "");
  const [color, setColor] = useState<HighlightColor>(annotation.color ?? "yellow");

  usePanelDialog(root, onDismiss);
  useEffect(() => {
    textarea.current?.focus();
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
      className="selection annotation"
      role="dialog"
      aria-modal="true"
      aria-label={t("selection.highlight")}
      tabIndex={-1}
      data-placement={position?.placement}
      style={style}
    >
      <header className="annotation__header">
        <p className="annotation__text">{annotation.text}</p>
        <button
          type="button"
          className="icon-button"
          aria-label={t("common.close")}
          onClick={onDismiss}
        >
          <Icon name="close" size={14} />
        </button>
      </header>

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
            aria-pressed={color === entry.name}
            onClick={() => setColor(entry.name)}
          />
        ))}
      </div>

      <textarea
        ref={textarea}
        className="selection__textarea"
        placeholder={t("selection.addNote")}
        aria-label={t("selection.note")}
        value={note}
        onChange={(event) => setNote(event.target.value)}
      />

      <div className="selection__actions">
        <button type="button" className="selection__button" onClick={onDelete}>
          {t("annotation.delete")}
        </button>
        <button type="button" className="selection__button" onClick={onDismiss}>
          {t("common.cancel")}
        </button>
        <button
          type="button"
          className="selection__button selection__button--primary"
          onClick={() => onSave(note.trim() || null, color)}
        >
          {t("annotation.save")}
        </button>
      </div>
    </div>
  );
}
