import { useEffect, useRef } from "react";
import type { Annotation } from "../api/client";
import { Icon } from "../components/Icon";
import { colorCss } from "./annotations";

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
  const panel = useRef<HTMLDivElement>(null);

  useEffect(() => {
    panel.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") {
        return;
      }
      event.preventDefault();
      onClose();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose]);

  return (
    <div
      ref={panel}
      className="reader__panel"
      role="dialog"
      aria-modal="true"
      aria-label="Notes"
      tabIndex={-1}
    >
      <header className="reader__panel-header">
        <h2 className="reader__panel-title">Notes</h2>
        <button type="button" className="icon-button" aria-label="Close" onClick={onClose}>
          <Icon name="close" size={15} />
        </button>
      </header>

      <div className="notes__export">
        <button type="button" className="button--plain" onClick={() => onExport("markdown")}>
          Export as Markdown
        </button>
        <button type="button" className="button--plain" onClick={() => onExport("json")}>
          Export as JSON
        </button>
      </div>

      {annotations.length === 0 && (
        <p className="reader__panel-empty">Select text to add a highlight, or bookmark a page.</p>
      )}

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
                title="Jump to this annotation"
              >
                <span className="notes__text">{bookmark ? "Bookmark" : annotation.text}</span>
                {annotation.note && <span className="notes__note">{annotation.note}</span>}
                <span className="notes__percent">{percent}</span>
              </button>
              <button
                type="button"
                className="icon-button notes__delete"
                aria-label="Delete annotation"
                title="Delete"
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
