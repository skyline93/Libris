import { useRef } from "react";
import { useTranslation } from "react-i18next";
import type { Annotation } from "../api/client";
import { Icon } from "../components/Icon";
import { colorCss } from "./annotations";
import { usePanelDialog } from "./usePanelDialog";

interface NotesDrawerProps {
  annotations: Annotation[];
  onSelect: (annotation: Annotation) => void;
  onDelete: (annotation: Annotation) => void;
  onExport: (format: "markdown" | "json") => void;
  onClose: () => void;
}

export function NotesDrawer({
  annotations,
  onSelect,
  onDelete,
  onExport,
  onClose,
}: NotesDrawerProps) {
  const { t } = useTranslation();
  const panel = useRef<HTMLDivElement>(null);

  usePanelDialog(panel, onClose, { delay: 150 });

  return (
    <div
      ref={panel}
      className="reader__panel"
      role="dialog"
      aria-modal="true"
      aria-label={t("reader.notes")}
      tabIndex={-1}
    >
      <header className="reader__panel-header">
        <h2 className="reader__panel-title">{t("reader.notes")}</h2>
        <button
          type="button"
          className="icon-button"
          aria-label={t("common.close")}
          onClick={onClose}
        >
          <Icon name="close" size={15} />
        </button>
      </header>

      <div className="notes__export">
        <button type="button" className="button--plain" onClick={() => onExport("markdown")}>
          {t("reader.exportMarkdown")}
        </button>
        <button type="button" className="button--plain" onClick={() => onExport("json")}>
          {t("reader.exportJson")}
        </button>
      </div>

      {annotations.length === 0 && <p className="reader__panel-empty">{t("reader.notesEmpty")}</p>}

      <ol>
        {annotations.map((annotation) => {
          const percent = `${Math.round(annotation.fraction * 100)}%`;
          const bookmark = annotation.kind === "bookmark";
          return (
            <li key={annotation.id} className="notes__item">
              {bookmark ? (
                <span className="notes__bookmark">
                  <Icon name="bookmark" size={12} filled />
                </span>
              ) : (
                <span
                  className="notes__mark"
                  style={{ background: colorCss(annotation.color) }}
                  aria-hidden="true"
                />
              )}
              <button
                type="button"
                className="notes__body"
                onClick={() => onSelect(annotation)}
                title={t("reader.jumpAnnotation")}
              >
                <span className="notes__text">
                  {bookmark ? t("reader.bookmarkLabel") : annotation.text}
                </span>
                {annotation.note && <span className="notes__note">{annotation.note}</span>}
                <span className="notes__percent">{percent}</span>
              </button>
              <button
                type="button"
                className="icon-button notes__delete"
                aria-label={t("reader.deleteAnnotation")}
                title={t("common.delete")}
                onClick={() => onDelete(annotation)}
              >
                <Icon name="trash" size={14} />
              </button>
            </li>
          );
        })}
      </ol>
    </div>
  );
}
